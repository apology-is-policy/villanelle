# Complete ordered-query baseline

Compiler 0.305.0, Apple M2, LLVM 22.1.8 `opt default<O3>` and `llc -O3`,
Rust `opt-level=3`. Each input is an already sorted vector of u32 values `i / 3`.
The independent oracle is Python `bisect_left`/`bisect_right`; Rust also checks
against a linear traversal outside timing. Every native result is checked.

Run on arm64 macOS, from the checkout root:

```sh
python3 -B experiments/ordered_bounds/measure.py ./bin/vnc \
  ../../work/llvm-22.1.8/install/bin /tmp/vn-bounds-results
```

Thirteen retained shuffled trials follow one discarded trial. The timed boundary
includes the complete public library call, its comparator and internal helper
calls. Input construction, command-line decoding and output checks are excluded.
Each observation is one query in a fresh process; small Rust times include clock
resolution and cold-call noise. This is a baseline, not a steady-state throughput
or significance claim. Allocation counting uses separate binaries and a separate
peak-memory pass; timing does not include those counters.

| Operation / case | Villanelle median | Rust median | VN allocations + reallocations | VN requested / peak-extra bytes |
| --- | ---: | ---: | ---: | ---: |
| Lower / empty | 16.208 µs | 42 ns | 25 + 3 | 8,584 / 6,096 |
| Lower / 128 middle | 80.667 µs | 83 ns | 248 + 19 | 38,048 / 11,872 |
| Lower / 4,096 middle | 114.125 µs | 208 ns | 403 + 29 | 54,028 / 11,872 |
| Upper / 4,096 middle | 103.166 µs | 250 ns | 422 + 29 | 56,781 / 11,872 |
| First equal / 4,096 middle | 128.000 µs | 250 ns | 454 + 34 | 63,481 / 14,960 |
| First equal / 4,096 miss | 123.042 µs | 292 ns | 416 + 31 | 59,395 / 14,768 |

Rust makes zero allocations in every measured query. Its baseline uses
`slice.partition_point`; first-equivalent search adds `get` and equality checking.
Both queries perform zero source element moves. Returning a found scalar in the
runner happens outside the Villanelle timing boundary; Rust copies that one scalar
inside its query, so this does not give Villanelle extra measured work. Neither
algorithm owns or rebuilds the source during the timed operation. Runtime u32
payload slots are 136 bytes versus Rust's 4-byte u32; metadata transport remains.

The 4,096-middle lower bound performs twelve borrowed element reads and twelve
comparisons. Its generated IR still routes those through the generic ABI. Scoped
allocation attribution is:

| ABI operation | Calls | Allocations | Reallocations | Requested bytes |
| --- | ---: | ---: | ---: | ---: |
| Reference formation | 52 | 128 | 2 | 5,678 |
| Collection read | 12 | 96 | 12 | 6,648 |
| Nested control call | 13 | 53 | 0 | 14,420 |
| Outcome routing | 29 | 42 | 0 | 2,630 |
| Reference evidence | 52 | 36 | 12 | 6,432 |
| Binary expression | 27 | 27 | 0 | 7,344 |
| Completion | 14 | 16 | 0 | 358 |
| Outer call | 1 | 5 | 0 | 1,270 |
| Frame growth | 14 | 0 | 3 | 9,248 |

Those totals reconcile to 403 allocations, 29 reallocations and 54,028 bytes.
The gap is generic reference, comparator and control transport on a logarithmic
algorithm, not element movement or an accidental linear scan. Live checked
arithmetic already uses the direct scalar lowering from 0.296. The next performance
pass should prove the effect-free binary-search stepping graph and keep its scalar
state/comparands native, retaining checked fallback for resources, effects,
observations, scripts and unsupported comparison shapes. Do not recognize a
shortcut by library or control name, or assume ordering laws from an interface.

Raw timings, allocations, ABI attribution and environment are in [results](results/).
Emitted IR is retained in the maintained work evidence directory. Temporary native
binaries/runtime extraction are removed by the harness. The source library remains
experimental; this checkpoint makes no parity claim and does not change the compiler.

## Scalar binary-search advances in 0.306

The compiler proves the scalar comparator's three outcomes, then all six advancing
paths (before/equal/after × lower/upper). It does not recognize a library/control
name or assume sortedness. A guarded runtime helper keeps start/count and the u32
comparands native, preserving one completed comparator activation/frame identity
per skipped advance. The terminal iteration remains authored code. Reference
root/projection evidence, actual value shape, interval bounds and canonical live
arithmetic are validated before updating state. Unsupported values, resource-bearing
elements, effects, scripts, tracing and fuel retain checked execution. An unsorted
input still follows the original algorithm; optimization does not add an ordering
assumption or promise a valid bound for such an input.

Final paired packaged compilers use their own IR/runtime, with the same source,
inputs, optimization settings and measurement boundary as the baseline:

| Operation / case | 0.305 | 0.306 | Rust | Speedup |
| --- | ---: | ---: | ---: | ---: |
| Lower / 128 middle | 83.291 µs | 21.125 µs | 83 ns | 3.94× |
| Lower / 4,096 middle | 123.834 µs | 25.666 µs | 167 ns | 4.82× |
| Upper / 4,096 middle | 106.334 µs | 23.667 µs | 209 ns | 4.49× |
| First equal / 4,096 middle | 134.250 µs | 48.834 µs | 209 ns | 2.75× |
| First equal / 4,096 miss | 140.833 µs | 30.125 µs | 292 ns | 4.67× |

The 4,096-middle lower bound falls from 403 to 25 allocations and 29 to 3
reallocations. Requested bytes fall 54,028 → 8,584; peak extra usable storage falls
11,872 → 6,096. Lower and upper bounds now have the same allocation counts as their
empty case. A first-equivalent hit falls 454 → 76 allocations, 34 → 8 reallocations,
63,481 → 22,837 requested bytes and 14,960 → 11,936 peak bytes. Rust remains at zero
allocations. Neither implementation moves source elements; generic resident payload
width is unchanged. Remaining costs are fixed call/frame transport and checked
confirmation/loan creation, with a 154× lower-bound and 234× first-hit timing gap in
these cold single-query measurements. Very short Rust samples can be zero at clock
resolution; ratios use medians and should not be read as steady-state throughput.

Empty lower-bound median increases 17.333 → 18.625 µs (7.5%) and empty upper increases
17.750 → 18.625 µs (4.9%), with unchanged allocation counts. Their timing ranges
substantially overlap; this experiment does not establish the cause or significance
of those small-case differences. There is no across-the-board parity claim.

Validation includes renamed controls, both comparison directions, rejected effects
on either advancing path, wrong-step rejection, invalid reference evidence and
intervals, original/expanded LLVM O2/O0 versus Rust, projected source owners,
terminal effects, unsorted inputs, scripts, fuel cutoffs and later fault identities.
The final selected suite passes 580 cases plus the structural proof test, with
focused rechecks after the provenance guard was tightened. Package CLI/LSP/cold
Hello/HTTP and 48 editor checks pass. Both Linux musl targets cross-link the new
helper; Linux executables were not run on this M2.

[Final raw evidence and per-case summary](results/0.306/).
Reproduce a paired run with `--previous-vnc /path/to/vnc-0.305` added to the command
above. Keep timing runs separate from compiler/test jobs. The remaining transport
and wide-payload gaps stay documented as the supported source-library adoption
checkpoint proceeds.

## Villanelle v2: the typed backend (2 December 2026)

The same queries, written in Rails for the v2 crate and compiled by its LLVM
backend, which has no runtime: [`v2/bounds.rails`](v2/bounds.rails) is
checked by `vn2 check` (129 validated certificates, no index check left in the
code) and its 15 runs agree in the oracle and the erased semantics (`vn2
test`). `vn2 emit-llvm` and `vn2 emit-c` give the module and its C interface,
which [`v2/driver.c`](v2/driver.c) calls; [`v2/bounds.rs`](v2/bounds.rs) is the
Rust baseline, the queries of `bounds.rs` above. Each case is an operation, a
length of the sorted vector `i / 3`, and the needles: one of the four needles
of the v1 cases in every query, or a pseudorandom sequence of needles in
`0..=n/3+1`, the same in both programs, so that the branches of a search are
not learnt from one repeated needle. Each timing is 200,000 queries, each a
call through a function pointer the compiler cannot see through (the
module's exported control in C, the Rust query function, which inlines
`partition_point`); the needles and the vector are made before the timer
starts. Every result of every trial is checked against Python's `bisect`: the
first query's index and value, and a sum over all queries. Thirteen trials
in a shuffled order, the first discarded; the cells are medians. Apple M2,
load average 3.5 to 3.8; vn2 at `662acd5`, the module and the driver compiled
together by Apple clang 21 at `-O3 -flto`, Rust 1.97.1 at `-C opt-level=3`.

```sh
python3 -B experiments/ordered_bounds/v2/measure.py PATH/TO/vn2 experiments/ordered_bounds/results/v2
```

`lower_bound` and `upper_bound` search as `partition_point` does: the size of
the range shrinks by the same amount whichever way the comparison goes, and
only the start is chosen by it, which LLVM compiles to a conditional select
(`csel`) in both languages. `library_lower_bound` is the search of
`library/ordered_search.txt` in the corpus, at u32: it chooses both the start
and the count, and compiles to a branch.

| Operation | Cases | Worst ratio (Villanelle / Rust) | Geometric mean | Above 1.2 |
| --- | ---: | ---: | ---: | ---: |
| `lower_bound` | 25 | 1.128 (1,048,576, random) | 0.941 | 0 |
| `upper_bound` | 25 | 1.082 (8, middle) | 0.934 | 0 |
| `first_equal` | 25 | 1.120 (8, middle) | 0.921 | 0 |
| `library_lower_bound` | 25 | 5.725 (4,096, random) | 1.098 | 6 |

Nanoseconds per query, Villanelle / Rust (ratio), for some of the cases;
[every case](results/v2/summary.csv), [every trial](results/v2/trials.csv):

| Length, needles | `lower_bound` | `upper_bound` | `first_equal` | `library_lower_bound` |
| --- | ---: | ---: | ---: | ---: |
| 128, middle | 4.40 / 4.23 (1.04) | 4.40 / 4.31 (1.02) | 4.81 / 4.66 (1.03) | 4.57 / 4.13 (1.11) |
| 128, random | 4.45 / 4.20 (1.06) | 4.52 / 4.25 (1.06) | 5.51 / 5.89 (0.94) | 22.09 / 4.24 (5.21) |
| 4,096, middle | 7.14 / 7.51 (0.95) | 7.18 / 7.80 (0.92) | 7.92 / 8.31 (0.95) | 5.94 / 7.63 (0.78) |
| 4,096, random | 7.38 / 7.78 (0.95) | 7.27 / 7.77 (0.94) | 8.31 / 9.55 (0.87) | 45.98 / 8.03 (5.72) |
| 1,048,576, middle | 14.78 / 15.49 (0.95) | 15.46 / 15.92 (0.97) | 15.95 / 15.90 (1.00) | 11.55 / 15.43 (0.75) |
| 1,048,576, random | 43.45 / 38.53 (1.13) | 39.04 / 39.86 (0.98) | 40.73 / 41.70 (0.98) | 118.23 / 39.29 (3.01) |

Neither program allocates in a query: zero allocations, zero requested and
zero peak extra bytes in every case, counted on one query outside the timer
(the module's `malloc`, `realloc` and `free` are renamed to counting
functions of the driver; Rust uses the counting allocator of
`ordered_maps`). So the three queries in the shape of `partition_point` are
within 1.2× of Rust in time, allocations and peak memory on every case
measured. The shape of the corpus library is not: with one needle repeated
its branch is learnt and it is as fast or faster, and with random needles it
takes 3 to 5.7 times as long, by the mispredicted branch of each step. That
is the library's choice, not the compiler's: written as `partition_point`
is, the same compiler gives the select.

Since the second kernel, `measure.py` keeps only the cases, the arguments and
the check, and the rest is [`../v2_measure.py`](../v2_measure.py), alike for
every kernel; the results above were written by the script as it was at
`4620ce6`, which named the column of `trials.csv` `nanoseconds_per_query`.

A first version of the driver read two pointers for each query and tested
one, where the Rust loop reads one; with it `first_equal` on 8 elements and a
missing needle took 1.27 times as long as Rust's (3.41 against 2.68 ns, stable
over the trials). The driver now has one loop for each kind of query.
Seen in the code and not measured apart: the backend gives the vector
parameter no `dereferenceable` or `nonnull`, so in `library_lower_bound` the
load of the data pointer stays in the loop; in the other shape a read before
the loop lets LLVM hoist it.
