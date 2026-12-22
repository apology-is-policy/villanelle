# The stable sort with a comparator that its merge reads once

The merge of the library's stable sort compares two rows, moves one, and
begins again. The comparator is a borrowed value (here a struct with the
direction). Compiled code read it again for every row, because nothing told
LLVM that a move of a row cannot change it. Rust's merge of the same
algorithm reads the direction once and has a loop for each. This study times
the sort before and after the merge says so (finding RB36), and a third
compiler that says it of every shared borrow.

| Name | Slot in `raw/` | What it is |
| --- | --- | --- |
| `before` | `published` | the library's sort as the compiler of `63756a34` makes it |
| `rule` | `block_move` | the same with the comparator of the merge marked `noalias readonly` (`c644f3d1`) |
| `all borrows` | `current` | the same with every shared borrow of a type without a cell marked so (`7e424cea`, an experiment) |
| Rust | `rust_matched` | the same Powersort in Rust, with the same insertion |
| `std` | `rust_std` | `slice::sort_by` of Rust's standard library |

The module of `rule` differs from that of `before` in one line, the parameter
of the merge. The module of `before` is, byte for byte, the `current.ll` of the
study [`../block_move`](../block_move/README.md) (SHA-256 `2c892eaa…7045` on
all six machines). The program, the driver, the 108 workloads, the 12 rounds,
the two link orders and the steady allocator are that study's too, and its
report describes them. A ratio is the quotient of two medians of 11 rounds on
one machine in one link order.

## Hosts

The run is [50991952304](https://github.com/apology-is-policy/villanelle/actions/runs/50991952304)
of 22 December 2026, two machines of each of three GitHub-hosted runner kinds:

| Sample | CPU | Clang | Rust |
| --- | --- | --- | --- |
| ubuntu-22.04-1 | AMD EPYC 9V74 80-Core Processor | Ubuntu clang version 15.0.7 | rustc 1.97.1 |
| ubuntu-22.04-2 | AMD EPYC 9V74 80-Core Processor | Ubuntu clang version 15.0.7 | rustc 1.97.1 |
| ubuntu-24.04-1 | AMD EPYC 9V45 96-Core Processor | Ubuntu clang version 18.1.3 | rustc 1.97.1 |
| ubuntu-24.04-2 | AMD EPYC 7763 64-Core Processor | Ubuntu clang version 18.1.3 | rustc 1.97.1 |
| ubuntu-24.04-arm-1 | Neoverse-V3 | Ubuntu clang version 18.1.3 | rustc 1.97.1 |
| ubuntu-24.04-arm-2 | Neoverse-N2 | Ubuntu clang version 18.1.3 | rustc 1.97.1 |

No measured round of any sample takes a page fault.

## Against the same algorithm in Rust

For each of the three, the geometric mean of the ratios to Rust, how many of
the 108 are over 1.2, and the worst:

| Sample and link order | before | over 1.2 | worst | rule | over 1.2 | worst | all borrows | over 1.2 | worst |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| ubuntu-22.04-1, current first | 0.939 | 2 | 1.218 | 0.922 | 0 | 1.168 | 0.951 | 7 | 1.478 |
| ubuntu-22.04-1, published first | 0.952 | 2 | 1.227 | 0.925 | 0 | 1.153 | 0.959 | 11 | 1.463 |
| ubuntu-22.04-2, current first | 0.944 | 1 | 1.224 | 0.931 | 0 | 1.176 | 0.956 | 10 | 1.465 |
| ubuntu-22.04-2, published first | 0.946 | 2 | 1.216 | 0.923 | 0 | 1.170 | 0.958 | 11 | 1.383 |
| ubuntu-24.04-1, current first | 0.887 | 0 | 1.194 | 0.869 | 0 | 1.042 | 0.857 | 0 | 1.041 |
| ubuntu-24.04-1, published first | 0.912 | 0 | 1.153 | 0.895 | 0 | 1.041 | 0.872 | 0 | 1.034 |
| ubuntu-24.04-2, current first | 0.911 | 0 | 1.141 | 0.897 | 0 | 1.196 | 0.915 | 0 | 1.149 |
| ubuntu-24.04-2, published first | 0.934 | 0 | 1.189 | 0.885 | 0 | 1.156 | 0.900 | 0 | 1.147 |
| ubuntu-24.04-arm-1, current first | 0.917 | 0 | 1.057 | 0.909 | 0 | 1.057 | 0.913 | 0 | 1.070 |
| ubuntu-24.04-arm-1, published first | 0.918 | 0 | 1.069 | 0.904 | 0 | 1.050 | 0.908 | 0 | 1.040 |
| ubuntu-24.04-arm-2, current first | 0.951 | 0 | 1.139 | 0.939 | 0 | 1.147 | 0.938 | 0 | 1.135 |
| ubuntu-24.04-arm-2, published first | 0.938 | 0 | 1.111 | 0.927 | 0 | 1.104 | 0.918 | 0 | 1.106 |
| All 1,296 | 0.929 | 7 | 1.227 | 0.910 | 0 | 1.196 | 0.920 | 39 | 1.478 |

The seven misses of `before` are random ranks at 4,096 rows on the two EPYC
9V74, the gap that the earlier study left open on machines of that kind. There:

| Sample and link order | before, ascending | descending | rule, ascending | descending |
| --- | ---: | ---: | ---: | ---: |
| ubuntu-22.04-1, current first | 1.208 | 1.218 | 1.049 | 1.039 |
| ubuntu-22.04-1, published first | 1.202 | 1.227 | 1.051 | 1.072 |
| ubuntu-22.04-2, current first | 1.175 | 1.224 | 1.073 | 1.033 |
| ubuntu-22.04-2, published first | 1.205 | 1.216 | 1.052 | 1.041 |

So the gap was the reading of the comparator, and it is closed: no workload is
over 1.2 on any of the six machines.

## Every shared borrow marked: rejected

The third compiler is no better than `rule` where it matters and worse with
Clang 15: 39 of its ratios are over 1.2, all on the two machines with that
Clang and all on patterns that insert (`runs` 20, `duplicates` 11, `random` 8).
With Clang 18 its mean is within 3% of `rule`'s in either direction. The code
that Clang 15 makes of it was not read. The marking is not in the compiler.

## Work counted

`rule`, `before` and the matched Rust make the same comparisons, write the same
rows and ask the allocator for the same bytes on all 132 counted workloads (the
108 and sizes 0 and 1). `check.py` of the earlier study holds that.

## Reproducing

`python3 summarize.py > summary.csv` writes the 1,296 rows of ratios from
`raw/*.csv.gz`, with `rule` / `before` and `rule` / `std`, and the first table to
standard error. `../block_move/hosted.sh 63756a34 c644f3d1` made the run, from a
branch with the compiler of `7e424cea`, where `check.py` expected the block move
in the first module too.

This run was given no Intel processor. [`../placement`](../placement/README.md) has
three that were timed later. Not measured: Apple silicon, other row types and other
comparators.
