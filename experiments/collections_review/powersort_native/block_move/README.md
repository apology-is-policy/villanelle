# The stable sort with the block move and a borrowed struct that may be read

Three compilations of one program are timed in one process on each host,
with three Rust references:

| Name | What it is |
| --- | --- |
| `published` | `v2/library/ordering.rails` of `53bb30f3`, whose insertion exchanges neighbours, compiled by that commit |
| `block_move` | the library of `08ec7258`, whose insertion scans and then moves one block with `slide`, compiled by that commit |
| `current` | the same library, compiled with a parameter that borrows a struct marked `dereferenceable` (oracle section 16.211) |
| `rust_original` | the same Powersort in Rust with the insertion by exchanges (`rust.rs`) |
| `rust_matched` | the same with the insertion that scans and then calls `rotate_right(1)` (`block.py` writes it from `rust.rs`) |
| `rust_std` | `slice::sort_by` of Rust's standard library |

`consumer.rails` sorts owning rows of 32 bytes (a `u32` rank and a string)
by rank in either direction through a comparator that holds the direction
in a struct. The driver (`driver.c`) gives every implementation the same
rows and checks after each sort the rank, the original ordinal, the address,
the capacity and the bytes of every row's string. There are 108 workloads:
nine sizes (31, 32, 33, 63, 64, 65, 257, 4,096 and 32,768 rows), six
patterns (`sorted`, `reverse`, `equal`, `duplicates`, `random`, `runs`) and
two directions. Each is timed in 12 rounds, with the implementations in an
order that rotates; the first round is dropped and the median of the other
11 is taken. A ratio is the quotient of two such medians on one host in one
link order.

## Hosts

The run is [49336171085](https://github.com/apology-is-policy/villanelle/actions/runs/49336171085):
two machines of each of three GitHub-hosted runner kinds. The processors
are whatever the service gave.

| Sample | CPU | Clang | Rust |
| --- | --- | --- | --- |
| ubuntu-22.04-1 | Intel(R) Xeon(R) 6973P-C | Ubuntu clang version 15.0.7 | rustc 1.97.1 (8bab26f4f 2026-07-14) |
| ubuntu-22.04-2 | AMD EPYC 9V74 80-Core Processor | Ubuntu clang version 15.0.7 | rustc 1.97.1 (8bab26f4f 2026-07-14) |
| ubuntu-24.04-1 | AMD EPYC 9V74 80-Core Processor | Ubuntu clang version 18.1.3 (1ubuntu1) | rustc 1.97.1 (8bab26f4f 2026-07-14) |
| ubuntu-24.04-2 | INTEL(R) XEON(R) PLATINUM 8573C | Ubuntu clang version 18.1.3 (1ubuntu1) | rustc 1.97.1 (8bab26f4f 2026-07-14) |
| ubuntu-24.04-arm-1 | Neoverse-N2 | Ubuntu clang version 18.1.3 (1ubuntu1) | rustc 1.97.1 (8bab26f4f 2026-07-14) |
| ubuntu-24.04-arm-2 | Neoverse-N2 | Ubuntu clang version 18.1.3 (1ubuntu1) | rustc 1.97.1 (8bab26f4f 2026-07-14) |

The IR of each compilation is compiled by the runner's `clang -O3
-march=native`, the Rust references by `rustc -C opt-level=3 -C
target-cpu=native -C panic=abort`. The three modules of IR were the same
bytes on all six machines.

## Against the same algorithm in Rust

Of the 108 workloads, the number in which a compilation takes more than 1.2
times as long as its Rust reference:

| Sample and link order | `published` over its Rust | `block_move` over matched Rust | `current` over matched Rust | Worst `current` / matched Rust |
| --- | ---: | ---: | ---: | ---: |
| ubuntu-22.04-1, Xeon 6973P-C, current first | 8 | 42 | 0 | 1.113 |
| ubuntu-22.04-1, Xeon 6973P-C, published first | 3 | 44 | 0 | 1.161 |
| ubuntu-22.04-2, EPYC 9V74, current first | 16 | 37 | 1 | 1.205 |
| ubuntu-22.04-2, EPYC 9V74, published first | 7 | 43 | 3 | 1.209 |
| ubuntu-24.04-1, EPYC 9V74, current first | 6 | 33 | 2 | 1.217 |
| ubuntu-24.04-1, EPYC 9V74, published first | 2 | 47 | 1 | 1.221 |
| ubuntu-24.04-2, Xeon 8573C, current first | 0 | 20 | 0 | 1.090 |
| ubuntu-24.04-2, Xeon 8573C, published first | 0 | 10 | 3 | 1.252 |
| ubuntu-24.04-arm-1, Neoverse-N2, current first | 5 | 5 | 0 | 1.125 |
| ubuntu-24.04-arm-1, Neoverse-N2, published first | 1 | 1 | 0 | 1.140 |
| ubuntu-24.04-arm-2, Neoverse-N2, current first | 4 | 2 | 0 | 1.115 |
| ubuntu-24.04-arm-2, Neoverse-N2, published first | 6 | 5 | 0 | 1.139 |
| All 1,296 | 58 | 289 | 10 | |

With the block move alone the library is further from Rust with the same
insertion than the published library was from Rust with its own: the scan
reads the comparator's direction in every round (oracle section 16.209).
With the borrowed struct marked, 10 of 1,296 ratios are over 1.2 and the
worst is 1.252. Two workloads are over 1.2 in both link orders of a
machine: random ranks at 4,096 rows on the two EPYC 9V74 machines, at
1.205 and 1.208 ascending on one and 1.217 and 1.221 descending on the
other. The other six are over in one link order and at 0.79 to 1.20 in the
other. That gap was open here and is closed since 22 December 2026
([`../merge_rule`](../merge_rule/README.md)). On the two EPYC machines the inserting patterns
average 0.93 to 1.07 by size up to 65 rows, where most of the work is the
insertion, and 1.03 to 1.21 from 257 rows, where most of it is merging:
what is left belongs to the sizes that merge.

## What each change did

Geometric means of the ratios of a machine's two link orders. The inserting
patterns are `duplicates`, `random` and `runs`; `sorted`, `reverse` and
`equal` inputs are one run and never insert.

| Sample | `block_move` / `published`, inserting | `current` / `block_move`, inserting | `current` / matched Rust, inserting | `current` / `block_move`, sorted and reverse | `current` / `block_move`, equal | `current` / matched Rust, equal |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| ubuntu-22.04-1, Xeon 6973P-C | 1.030 | 0.741 | 1.000 | 0.911 | 1.222 | 0.779 |
| ubuntu-22.04-2, EPYC 9V74 | 0.858 | 0.829 | 1.034 | 0.847 | 1.134 | 0.799 |
| ubuntu-24.04-1, EPYC 9V74 | 0.766 | 0.844 | 1.055 | 0.799 | 1.048 | 0.706 |
| ubuntu-24.04-2, Xeon 8573C | 0.860 | 0.866 | 0.983 | 0.823 | 1.043 | 0.592 |
| ubuntu-24.04-arm-1, Neoverse-N2 | 0.718 | 0.896 | 0.893 | 0.918 | 0.987 | 0.935 |
| ubuntu-24.04-arm-2, Neoverse-N2 | 0.718 | 0.895 | 0.891 | 0.913 | 0.984 | 0.917 |
| All | 0.818 | 0.844 | 0.974 | 0.867 | 1.067 | 0.779 |

Over all 1,296 ratios the geometric mean of `current` / `published` is
0.808, of `block_move` / `published` 0.913 and of `current` / `block_move`
0.885.

Two things are worse than before:

- **Equal ranks under Clang 15.** On the Xeon 6973P-C, whose runner has
  Clang 15, `current` takes 1.24 to 1.71 times as long as `block_move` on
  12 of the 18 `equal` workloads in both link orders, those of 63 rows and
  more (0.61 ns a row where it took 0.36 at 4,096 rows). It is still 0.78
  of Rust's time there. On the EPYC 9V74 with Clang 15 the mean is 1.13;
  with Clang 18 it is 1.04 to 1.05 on x86-64 and 0.98 to 0.99 on arm64. An
  `equal` input is one run, so the time is that of the loop that finds a
  run. Its code was not read: why the older Clang makes it slower with the
  attribute is not known.
- **The block move alone on the Xeon 6973P-C with Clang 15** is no faster
  than the exchanges on the inserting patterns (1.030), where it is 0.72 to
  0.86 on the other five machines.

Against `slice::sort_by` the library takes 0.53 to 0.89 of the time on
`sorted`, `reverse`, `equal` and `runs` inputs and 1.00 to 1.41 on `random`
and `duplicates` (means by pattern and machine); the worst single ratio is
3.88, on `duplicates` at 32,768 rows. The standard library does not use
Powersort for those inputs. This run changes nothing there.

## Work counted

`counts.csv` of every machine has the same 132 workloads (the 108 and
sizes 0 and 1) with comparisons, rows written, the rows of the workspace,
the depth of the pending stack, and the allocator's calls and bytes
(`instrument.py` adds the reports to a copy of each module; `check.py`
holds the equalities). `current` and `block_move` do the same work in every
field, and the same as `rust_matched`; `published` the same as
`rust_original`. Between `block_move` and `published` everything is equal
but the rows written, which are fewer in 54 workloads and equal in 78. A
build with AddressSanitizer of `current` runs the workloads up to 257 rows.

## Page faults in the timed region

The first two-compiler run of this study
([49332441095](https://github.com/apology-is-policy/villanelle/actions/runs/49332441095))
had one workload, `runs` ascending at 32,768 rows, in which the new library
took 1.05 to 1.28 times the published one's time on all six samples. Its
rounds fell into two groups, about 0.3 ms apart on x86-64, for every
implementation. The driver now counts the minor page faults of the timed
region (`getrusage`). With the allocator as it comes, the slow rounds are
those in which the region takes 128 faults: the 512 KiB of the merge's
workspace, which glibc gives from fresh pages or from pages it kept,
depending on what earlier trials freed. Which rounds those are is the same
on every machine and in both link orders, and differs between
implementations, so a median over 11 rounds falls in one group for one
implementation and in the other for the next.

The ratios above are therefore taken with `STEADY=1`, which sets
`M_MMAP_THRESHOLD` and `M_TRIM_THRESHOLD` so that the allocator keeps its
pages: no measured round of any sample takes a fault. The same binaries
were also run with the allocator as it comes (`raw/default`): 220 of the
7,128 measured timings of each sample take faults. In the 17 pairs of
workload and implementation that have rounds of both kinds, the rounds with
faults take 1.15 to 1.25 times the others' time (`faults.py`), and in 184
of those 204 pairs over the 12 samples every round with the faults is
slower than every round without. At 32,768 rows on
the inserting patterns `current` / matched Rust ranges from 0.73 to 1.60
where it ranges from 0.73 to 1.19 with the steady allocator. Each
compilation asks for the same workspace as its Rust reference (the counts
above), so the faults are no part of the difference between them. The
earlier measurements of this sort
(`../insertion_workloads`) used the allocator as it comes.

## Reproducing

`python3 summarize.py > summary.csv` writes the 1,296 rows of ratios from
`raw/*.csv.gz` and the totals to standard error; `python3 summarize.py
raw/default` does the same for the other allocator mode, and `python3
faults.py raw/default` relates times to faults.

`hosted.sh PUBLISHED_COMMIT BLOCK_MOVE_COMMIT` (Linux) builds the three
compilers, emits and checks the modules, and times and counts them.
`workflow.yml` is the workflow of the run above: on a branch, put it in
place of `.github/workflows/v2.yml` and dispatch it. The run gave the
script `53bb30f3` and `08ec7258` from a branch that held this directory
and the compiler change before it was committed. The module that the
committed compiler (`be911b0b`) emits for `consumer.rails` is, byte for
byte, the `current.ll` that was timed (SHA-256 `2c892eaa…7045`).

Not measured: Apple silicon with a clock fine enough for the small
workloads (the macOS clock steps by a microsecond), other row types and
comparators, and AMD processors other than the EPYC 9V74.
