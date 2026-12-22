# The stable sort with one LLVM on both sides

A gap between the library's sort and the same sort in Rust can come from three
places: the module that `vn2` emits, the age of the Clang that compiles it, and the
place that the linker gives the code. The earlier studies settled the third
([`../placement`](../placement/README.md)) and mixed the first two: Rust 1.97.1
brings LLVM 22.1.6, and the hosted machines have Clang 15 or 18. Here the module is
also compiled by the `opt` and `llc` of the Rust toolchain itself, so what is left is
what the module costs.

| Variant | What it is |
| --- | --- |
| `clang` | the module through the machine's `clang -O3 -march=native` |
| `one LLVM` | the same module through `opt -passes='default<O3>'` and `llc -O3` of the Rust toolchain, for the machine's processor |
| `one LLVM, no wish` | the same without the nodes that ask for loops at a multiple of 32 bytes (finding RB37) |
| `rust` | the same Powersort in Rust with the same insertion, `-C opt-level=3 -C target-cpu=native` |

The program, the driver and the 108 workloads are those of
[`../block_move`](../block_move/README.md). Each variant is linked at 0, 16, 32 and
48 bytes modulo 64 and timed in 12 rounds, of which the first is dropped. A ratio is
the median of 11 rounds over the mean of Rust's medians at the four places on that
machine.

## Hosts

The run is [51047519075](https://github.com/apology-is-policy/villanelle/actions/runs/51047519075)
of 22 December 2026, two machines of each of three GitHub-hosted runner kinds. The
module was the same on all six (SHA-256 `fbb27c24…f109`).

| Machine | Processor | Its Clang |
| --- | --- | --- |
| ubuntu-22.04-1 | AMD EPYC 9V74 | 15.0.7 |
| ubuntu-22.04-2 | AMD EPYC 9V74 | 15.0.7 |
| ubuntu-24.04-1 | Intel Xeon Platinum 8573C | 18.1.3 |
| ubuntu-24.04-2 | Intel Xeon 6975P-C | 18.1.3 |
| ubuntu-24.04-arm-1 | Neoverse-N2 | 18.1.3 |
| ubuntu-24.04-arm-2 | Neoverse-N2 | 18.1.3 |

## Against the same algorithm in Rust

For each workload the slowest of the four places, over Rust's mean: the geometric
mean of the 108 ratios, how many are over 1.2, and the worst. `rust` is Rust's own
slowest place, so its distance from 1 is what the place alone does.

| Machine | clang | one LLVM | one LLVM, no wish | rust |
| --- | --- | --- | --- | --- |
| ubuntu-22.04-1 | 0.990, 3, 1.259 | 0.900, 0, 1.131 | 0.974, 0, 1.194 | 1.047, 0, 1.170 |
| ubuntu-22.04-2 | 0.989, 0, 1.179 | 0.898, 0, 1.124 | 0.969, 0, 1.158 | 1.040, 0, 1.148 |
| ubuntu-24.04-1 | 0.812, 0, 1.057 | 0.823, 0, 1.087 | 0.873, 0, 1.047 | 1.018, 0, 1.088 |
| ubuntu-24.04-2 | 0.787, 0, 1.075 | 0.824, 0, 1.090 | 0.860, 0, 1.084 | 1.036, 0, 1.160 |
| ubuntu-24.04-arm-1 | 0.927, 0, 1.140 | 0.927, 0, 1.162 | 0.931, 0, 1.162 | 1.021, 0, 1.198 |
| ubuntu-24.04-arm-2 | 0.930, 0, 1.140 | 0.930, 0, 1.157 | 0.935, 0, 1.170 | 1.023, 1, 1.236 |

- **With one LLVM on both sides no workload is over 1.2** on any machine, at any of
  the four places: 2,592 ratios, the worst 1.162. Without the wish the worst of as
  many is 1.194.
- Through the machine's own Clang 3 of 2,592 are over 1.2. All three are on one of
  the two EPYC 9V74 with Clang 15, at one place, for 32 and 33 rows in descending
  order (`random` 1.259 and 1.203, `duplicates` 1.231). At the other three places the
  worst on that machine is 1.145, and the second machine of the kind has none.
- On the two EPYC the newer LLVM takes 0.93 to 0.96 of the time of Clang 15. On the
  other four it takes 1.00 to 1.05 of the time of Clang 18.

So the module that `vn2` emits costs no workload more than 1.2 times the same
algorithm in Rust. The three misses belong to a compiler seven major versions older
than Rust's, at one place in four.

## Reproducing

`hosted.sh OUT` makes the run on Linux. `summarize.py raw/*.csv.gz` writes the ratios
for every place from the raw times. Not measured: Apple silicon in this form, other
row types and other comparators.
