# Collections review for the phase 5 library

On 5 December 2026 the author asked to be involved before any collection
representation or algorithm is chosen, with the relevant research, benchmark
workloads and results, the tradeoffs and a recommendation. This is that
review. The author answered its four questions on 7 December 2026, choosing
each recommendation (recorded in phase 5 of the [plan](../../docs/redesign-plan.md)):

- the library's `ordering.sort` is powersort;
- the phase 5 exit measures that sort against the same algorithm written in
  Rust (within 1.2×), as phase 4 measured its kernels, and keeps the gap to
  Rust's own sort recorded, in place of "stable merge sort in about 40 lines";
- a counted B+tree with array leaves is measured on the workloads below
  before the representation of the built-in map is chosen;
- if the map's representation changes, C hosts get accessor functions.

Sequences stay flat vectors. Nothing in the crate or the library has changed
yet.

Phase 5 of the [plan](../../docs/redesign-plan.md) ends when "the collection
library is rewritten idiomatically (stable merge sort in about 40 lines)".
The phase 4 kernels left three gaps for that rewrite: the sort of
`stable_ordering` against Rust's `sort_by_key`, the inserts of `ordered_maps`
against `BTreeMap`, and the corpus library's rotation in `sequence_storage`
(review, row 79 of section 3). Three choices follow from them:

1. which stable sort the library's `ordering.sort` uses;
2. how the built-in ordered map `k ⇀ v` is represented;
3. whether sequences stay flat vectors.

## How the candidates were measured

Each candidate is written in Rust, so that only the algorithm or the
representation differs: [`sorts.rs`](sorts.rs) and [`maps.rs`](maps.rs), one
file each, no dependencies. A Rust measurement predicts compiled Villanelle
here because phase 4 measured both on the same algorithm. The natural merge
sort of `stable_ordering` took 0.71 to 1.00 times the time of the same
algorithm in Rust on all nine inputs. The crate's map took 0.70 to 1.15 times
that of the same sorted array in Rust on all eight workloads. So a candidate's
ratio to Rust's library here is the ratio a Villanelle version would have,
within those bands. That holds as long as the backend keeps the parity it
has. A representation the crate does not have yet (a tree for `k ⇀ v`) was
not compiled.

Every sort result is checked against Rust's stable sort, identities included,
before any timing. Both maps give the same check value for every operation.
Times are medians of the timed trials, with the first discarded: 10 of 11
for the sorts and 8 of 9 for the maps. Each
trial times many sorts or operations through `black_box`, and the candidates
take turns in a shuffled order. The machine is an Apple M2, rustc 1.97.1 at
`-C opt-level=3 -C codegen-units=1`. The load average was 6 to 13 from other
work, so absolute times move between runs. `std` on 65,536 random records moved by
43% between two runs, while the ratios to it moved by at most 6%.

```sh
rustc --edition 2021 -C opt-level=3 -C codegen-units=1 experiments/collections_review/sorts.rs -o sorts
rustc --edition 2021 -C opt-level=3 -C codegen-units=1 experiments/collections_review/maps.rs -o maps
./sorts 11 > experiments/collections_review/results/sorts.csv    # about 40 s
./maps 9 > experiments/collections_review/results/maps.csv       # about 3 min
python3 -B experiments/collections_review/tables.py              # the tables below
```

[Every sort case](results/sorts.csv) · [every map case](results/maps.csv)

## 1. The stable sort

**Recommendation: powersort.** Natural runs are found (strict descents
reversed), and each run shorter than 32 is extended by insertion. The runs are
merged in the order of Munro and Wild's powersort, with one buffer of half the
length and a merge that branches. It is the most even of the merge sorts
here. From 256 values up it is never more than 1.43 times the fastest of them
on any input, and 1.02 times at the median. The figures below are for 256 to
65,536 values:

- sorted, reversed and equal input: 0.71 to 1.49 times Rust's time;
- input already partly sorted: 0.39 to 0.79 times, faster than Rust's sort,
  wherever its runs are longer than the minimum run (4,096 and 65,536 values;
  0.52 to 0.62 for a sorted input with a random tail at every size);
- random input: 1.1 to 3.9 times;
- few distinct keys: 1.4 to 8.7 times.

Its buffer is half that of the others. It is about 130 lines of Rust, so
about 140 to 170 in Rails, judging by the natural sort (124 lines of Rust and
132 of Rails, contracts included). At 16 values every sort takes tens of
nanoseconds, and the merge sorts take 0.13 to 6 times Rust's time.

### Research

- **Powersort** (J. I. Munro and S. Wild, *Nearly-Optimal Mergesorts*, ESA
  2018) chooses which adjacent runs to merge by a "power" computed from their
  midpoints. The merges come within a small constant of the optimal cost for
  the runs that exist, and the run stack is at most about log₂ n deep. CPython
  replaced Timsort's merge rules with it in 3.11. The `power` function here is
  CPython's `powerloop`.
- **Timsort** (T. Peters, `listsort.txt`, 2002) adds galloping. When one run
  keeps winning, the merge searches ahead exponentially, which saves
  comparisons on long blocks of equal or ordered keys. Its original
  merge-collapse rule did not keep the invariant it relied on. De Gouw et al.
  found that in 2015 by trying to verify OpenJDK's sort with KeY. That is a
  warning for a library whose indexes the checker must prove: powersort's rule
  has no such invariant.
- **Driftsort** (O. Peters and L. Bergdoll), Rust's stable sort since 1.81, is
  `std` here. It is not only a merge sort. It sorts short and random stretches
  with a stable quicksort, and partitions runs of few distinct keys. It uses
  sorting networks for small slices, and merges branchlessly from both ends. In
  Rust's sources its stable path is about 1,100 lines without comments
  (`core/src/slice/sort/stable` and `shared`, the small sorts included), much
  of it `unsafe`.

### Candidates

| Name | What it is | Rust lines |
| --- | --- | ---: |
| `corpus` | The merge of `docs/v2/corpus/library/ordering.txt`: singleton runs, then passes that merge adjacent pairs into a second buffer. This is the "about 40 lines" of the plan | 44 |
| `natural` | The `stable_ordering` kernel (`v2/sort.rails`): natural runs extended to 16, then passes over adjacent runs | 97 |
| `powersort` | As recommended above | about 130 |
| `bisecting` | `powersort`, but runs are extended by insertion with bisection, as Timsort does | about 145 |
| `branchless` | `powersort`, merging by selects instead of branches, as driftsort's merge does | about 145 |
| `std` | `slice::sort_by` (driftsort) | about 1,100 |

The inputs come in three record types. `small` is two u32, the first the key.
`text` is a 33-byte settings path with shared prefixes, as a string slice,
plus an identity. `wide` is 64 bytes keyed by a u32. Eight orders were used at
16, 256, 4,096 and 65,536 records:

- `random`: keys in 0..n;
- `few`: 8 distinct keys;
- `sorted`, `reversed` and `equal`;
- `mixed`: the periodic keys of `stable_ordering`;
- `runs`: sorted runs of about √n in random order;
- `tail`: sorted, with 1% random keys appended.

### Results

**small records, 65,536 values** (time as a multiple of `std`; `std` in µs)

| Input | `corpus` | `natural` | `powersort` | `bisecting` | `branchless` | `std` µs |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| random | 4.41 | 4.09 | 3.67 | 4.50 | 2.78 | 1,387.2 |
| few | 12.79 | 10.69 | 8.65 | 13.35 | 14.58 | 247.3 |
| sorted | 47.08 | 1.48 | 1.01 | 0.99 | 1.01 | 28.6 |
| reversed | 31.61 | 1.42 | 1.44 | 1.48 | 1.42 | 46.6 |
| equal | 47.20 | 1.48 | 0.99 | 1.00 | 0.99 | 31.3 |
| mixed | 6.08 | 5.40 | 4.43 | 7.37 | 9.79 | 347.9 |
| runs | 0.97 | 0.65 | 0.42 | 0.39 | 1.11 | 1,604.6 |
| tail | 5.16 | 3.15 | 0.52 | 0.57 | 1.32 | 291.7 |

**small records, 256 values**

| Input | `corpus` | `natural` | `powersort` | `bisecting` | `branchless` | `std` µs |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| random | 2.49 | 1.60 | 1.42 | 3.20 | 2.38 | 2.1 |
| few | 4.20 | 2.62 | 2.20 | 5.17 | 3.82 | 1.2 |
| sorted | 22.05 | 1.18 | 1.09 | 1.09 | 1.11 | 0.1 |
| reversed | 19.06 | 1.26 | 1.36 | 1.40 | 1.41 | 0.2 |
| equal | 22.84 | 1.16 | 1.06 | 1.08 | 1.09 | 0.2 |
| mixed | 2.56 | 1.71 | 1.50 | 3.40 | 2.47 | 2.0 |
| runs | 2.15 | 1.12 | 1.18 | 1.97 | 2.14 | 1.7 |
| tail | 4.36 | 0.75 | 0.54 | 0.55 | 1.21 | 0.8 |

**text records, 65,536 values** (each comparison reads two strings)

| Input | `corpus` | `natural` | `powersort` | `bisecting` | `branchless` | `std` µs |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| random | 2.10 | 2.46 | 1.99 | 2.34 | 2.52 | 8,392.5 |
| few | 3.93 | 5.27 | 3.03 | 4.72 | 5.99 | 2,177.5 |
| sorted | 15.91 | 1.01 | 1.01 | 0.97 | 1.00 | 220.0 |
| reversed | 12.27 | 0.92 | 0.71 | 0.73 | 0.82 | 454.6 |
| equal | 14.07 | 0.75 | 0.73 | 0.93 | 0.63 | 350.9 |
| mixed | 3.31 | 4.92 | 3.46 | 4.61 | 6.65 | 2,097.4 |
| runs | 0.65 | 0.70 | 0.40 | 0.38 | 1.10 | 6,879.4 |
| tail | 2.79 | 2.88 | 0.53 | 0.51 | 1.06 | 1,412.2 |

**wide records, 65,536 values** (each move copies 64 bytes)

| Input | `corpus` | `natural` | `powersort` | `bisecting` | `branchless` | `std` µs |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| random | 1.92 | 1.75 | 1.65 | 2.00 | 1.46 | 4,974.0 |
| few | 3.69 | 3.13 | 3.19 | 4.22 | 4.59 | 1,436.5 |
| sorted | 28.14 | 0.86 | 0.94 | 0.97 | 0.85 | 101.6 |
| reversed | 12.33 | 0.97 | 1.06 | 1.10 | 0.95 | 258.6 |
| equal | 35.51 | 1.03 | 1.00 | 1.18 | 0.97 | 83.4 |
| mixed | 1.53 | 1.62 | 1.77 | 2.33 | 2.92 | 1,938.2 |
| runs | 0.93 | 0.61 | 0.65 | 0.67 | 1.12 | 2,715.3 |
| tail | 5.81 | 2.99 | 0.53 | 0.56 | 1.07 | 462.2 |

**Comparisons, 65,536 values.** The counts are the same for every record type.
The one exception is `std`: its small sorts depend on the size of the type, so
its counts are for small records.

| Input | `corpus` | `natural` | `powersort` | `bisecting` | `branchless` | `std` |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| random | 965,857 | 1,867,840 | 1,284,775 | 963,827 | 1,284,775 | 1,628,946 |
| few | 922,131 | 1,798,337 | 1,182,514 | 918,957 | 1,182,514 | 496,818 |
| sorted | 524,288 | 65,536 | 65,536 | 65,536 | 65,536 | 131,070 |
| reversed | 524,288 | 65,535 | 65,535 | 65,535 | 65,535 | 65,535 |
| equal | 524,288 | 65,536 | 65,536 | 65,536 | 65,536 | 131,070 |
| mixed | 957,406 | 1,868,307 | 1,281,543 | 956,149 | 1,281,543 | 682,397 |
| runs | 705,674 | 1,045,165 | 481,244 | 481,244 | 481,244 | 739,713 |
| tail | 530,154 | 847,718 | 138,974 | 135,818 | 138,974 | 204,987 |

**Extra memory, 65,536 small records.** `corpus`, `natural` and `std` request
one buffer of n records (524,288 bytes) on random input. `natural` requests
none for input that is one run, but `corpus` and `std` still do. The powersort
variants peak at 393,600 bytes in 14 requests, because their buffer grows by
doubling up to n/2 records. An implementation would reserve n/2 once (262,144
bytes, one request).

### Tradeoffs

- **The plan's "about 40 lines" is `corpus`.** It does no run detection. On
  sorted, reversed and equal input it makes n log₂ n / 2 comparisons where the
  others make n − 1 (8 times as many at 65,536). It takes 7 to 53 times Rust's
  time there, from 256 values up. It makes the fewest comparisons on random
  input (n log₂ n). Meeting the exit with it would ship
  a sort that is slow on the inputs programs most often sort again.
- **Run detection is most of the difference.** `natural` adds it and takes
  0.86 to 1.48 times Rust's time on sorted input. Powersort's merge order then turns every
  partly sorted input into a win, because it merges runs of unequal length in
  a balanced order. `natural` merges them pairwise by position.
- **Random keys and few distinct keys are where driftsort wins.** No merge
  sort here closes those gaps. Powersort takes 1.1 to 3.9 times on random keys
  and 1.4 to 8.7 times on few distinct keys. Driftsort closes them with a quicksort and small sorting
  networks, about 1,100 lines that a Villanelle version would have to carry
  with every index proved. `branchless` gains on random small records (2.78
  against 3.67) but loses on every input whose branches predict well (mixed
  9.79, few 14.58). The kernel saw the same on 2 December.
- **Comparisons cost more when the comparator is a user's control.** A
  comparator may be expensive or have effects, and the corpus allows effects.
  `bisecting` makes the fewest comparisons of any candidate. On random input
  that is n log₂ n, as few as `corpus`, and on partly sorted input as few as
  `powersort`. It is slower wherever a comparison is
  cheap, even for the strings here (2.34 against 1.99 on random text). The
  number of comparisons is not promised by the library contract (v1 said so,
  and the corpus keeps that).
- **Memory:** powersort's buffer is n/2 records, the others' is n.
- **Proof burden:** every index of the Rails version must be proved by the
  checker, as the natural kernel's were (401 validated certificates, no index
  check left). Powersort adds a run stack and the `power` function. Its
  arithmetic stays below 2n, so a `usize` does not overflow.

### Open within this choice

- Galloping (Timsort) would cut the comparisons and time on `few` and
  `mixed`, at about 100 lines more. It is not measured here.
- The plan's exit wording. A sort of about 150 lines meets "rewritten
  idiomatically" but not "about 40 lines". One option: measure the library
  sort against the same algorithm in Rust, as phase 4 measured its kernels,
  and keep the gap to driftsort recorded.

## 2. The built-in ordered map

The crate's map is a sorted array of entries searched by bisection. `pop_first`
leaves the rest of the buffer, so it is O(1) (2 December). The candidate is a
B-tree, measured as Rust's `BTreeMap`: B = 6, so 5 to 11 keys a node.
`BTreeMap` keeps no counts, so its `entry_at` walks the entries in order. An
order-statistic B-tree keeps the size of each subtree and finds a position in
O(log n) steps, but it was not measured. Keys are u32 (spread by a
multiplicative hash) and 33-byte settings paths with shared prefixes. Sizes
are 8 to 32,768. The operations are those of the core: `insert` (in random
and in ascending order), `get` (half of the probes miss), `pop_first` until
empty, `remove` of every key in random order, and `entry_at` at random
positions. Two more are measured: an ordered scan, and `churn`, which inserts
a new key and removes an old one n times at constant size, as a cache does.

**Recommendation, for discussion: measure a counted B+tree before choosing.**
(The author chose this on 7 December 2026. It is measured below, in "The counted
B+tree".)
Its leaves would be sorted arrays of up to about 64 entries, and its inner
nodes would keep counts. A map that fits in one leaf would be exactly today's
array, with today's speed and layout. A larger map would keep the array's
scans and positions and get the tree's inserts and removes. This candidate is
not measured. The two measured representations each lose badly somewhere, as
the tables show.

**u32 keys** (ns per operation, sorted array / B-tree, and their ratio)

| Operation | 8 | 64 | 512 | 4,096 | 32,768 |
| --- | ---: | ---: | ---: | ---: | ---: |
| `insert_random` | 17.3 / 15.2 (1.14) | 27.9 / 29.6 (0.94) | 43.2 / 23.6 (1.83) | 145.4 / 59.9 (2.43) | 1,184.4 / 88.6 (13.37) |
| `insert_ascending` | 12.8 / 7.6 (1.68) | 26.6 / 26.6 (1.00) | 9.5 / 18.1 (0.52) | 10.7 / 39.3 (0.27) | 16.2 / 53.1 (0.31) |
| `get` | 2.4 / 2.8 (0.84) | 4.8 / 6.2 (0.77) | 8.9 / 8.9 (1.01) | 25.5 / 42.7 (0.60) | 46.3 / 70.2 (0.66) |
| `scan` | 0.6 / 0.6 (0.94) | 0.2 / 0.7 (0.25) | 0.1 / 0.7 (0.21) | 0.2 / 0.7 (0.22) | 0.2 / 2.5 (0.07) |
| `pop_first` | 0.8 / 10.5 (0.08) | 1.2 / 27.5 (0.04) | 0.7 / 20.1 (0.03) | 0.7 / 22.4 (0.03) | 0.8 / 24.0 (0.03) |
| `remove_random` | 9.4 / 12.6 (0.75) | 20.8 / 23.3 (0.89) | 37.6 / 23.3 (1.62) | 164.4 / 78.9 (2.08) | 1,398.1 / 108.4 (12.90) |
| `entry_at` | 0.5 / 5.3 (0.10) | 0.6 / 39.8 (0.02) | 0.6 / 276.8 (<0.01) | 0.7 / 2,775 (<0.01) | 0.9 / 35,984 (<0.01) |
| `churn` | 37.2 / 43.2 (0.86) | 53.3 / 37.7 (1.41) | 120.8 / 62.9 (1.92) | 611.6 / 151.1 (4.05) | 5,061.0 / 197.3 (25.64) |
| bytes per entry | 8 / 13 | 8 / 14 | 8 / 16 | 8 / 15 | 8 / 15 |
| allocations to build | 2 / 1 | 5 / 8 | 8 / 69 | 11 / 546 | 14 / 4,381 |

**string keys** (ns per operation, sorted array / B-tree, and their ratio;
bytes include the 33 bytes of each key's text)

| Operation | 8 | 64 | 512 | 4,096 | 32,768 |
| --- | ---: | ---: | ---: | ---: | ---: |
| `insert_random` | 39.2 / 23.0 (1.70) | 93.0 / 36.2 (2.57) | 188.2 / 67.6 (2.78) | 726.0 / 144.4 (5.03) | 6,342.1 / 199.8 (31.74) |
| `insert_ascending` | 33.3 / 15.5 (2.14) | 49.8 / 37.7 (1.32) | 63.0 / 72.0 (0.88) | 100.0 / 101.3 (0.99) | 125.3 / 112.9 (1.11) |
| `get` | 24.1 / 10.2 (2.36) | 38.5 / 22.3 (1.72) | 81.8 / 42.2 (1.94) | 156.9 / 114.2 (1.37) | 280.1 / 170.9 (1.64) |
| `scan` | 0.6 / 0.9 (0.74) | 0.3 / 0.8 (0.40) | 0.2 / 0.8 (0.29) | 0.2 / 1.8 (0.14) | 0.5 / 3.0 (0.15) |
| `pop_first` | 14.7 / 34.0 (0.43) | 11.7 / 32.3 (0.36) | 12.3 / 35.4 (0.35) | 15.2 / 41.8 (0.36) | 21.8 / 48.0 (0.45) |
| `remove_random` | 41.2 / 38.1 (1.08) | 74.0 / 42.7 (1.73) | 188.2 / 76.1 (2.47) | 695.9 / 148.7 (4.68) | 5,731.6 / 209.1 (27.41) |
| `entry_at` | 0.8 / 7.4 (0.10) | 0.6 / 37.0 (0.02) | 0.7 / 294.8 (<0.01) | 0.7 / 2,555 (<0.01) | 1.0 / 36,328 (<0.01) |
| `churn` | 155.3 / 109.6 (1.42) | 227.4 / 85.4 (2.66) | 491.6 / 170.8 (2.88) | 2,660.9 / 351.4 (7.57) | 22,287.2 / 427.5 (52.13) |
| bytes per entry | 65 / 73 | 65 / 74 | 65 / 78 | 65 / 77 | 65 / 77 |
| allocations to build | 2 / 1 | 5 / 8 | 8 / 69 | 11 / 546 | 14 / 4,381 |

### Research

- **B-trees** (R. Bayer and E. McCreight, 1972) keep every operation at
  O(log n) with nodes the size of a few cache lines. Rust's `BTreeMap` is
  one. A **B+tree** keeps the entries only in its leaves. Scans then read
  consecutive arrays, as the flat map does, and inner nodes hold only
  separators.
- **Order-statistic (counted) trees** keep each subtree's size in its parent,
  so a position is found in O(log n) steps. Simon Tatham's "counted B-trees"
  describe the B-tree form. `entry_at` needs one, or iteration by position
  becomes O(n) a step.
- **Adaptive radix trees** (Leis, Kemper and Neumann, ICDE 2013) were
  measured for v1 on the same settings keys (`ordered_maps`, first table).
  They led on lookup at 4,096 entries, the B-tree led on insertion and
  draining, and the flat array led on scans. They take 2.2 times the B-tree's
  memory there, and work only for keys ordered by their bytes. Not proposed.
- **Small-size optimizations** keep small collections inline or flat and
  promote them past a threshold. Many runtimes do this. Here the sorted array
  is not uniformly better even at 8 entries: string inserts and lookups are
  slower than the tree's.

### Tradeoffs

- **The sorted array** has the fastest scans from 64 entries up (4 to 14
  times for u32, 2.5 to 7 for strings). It also has the fastest `pop_first`
  (12 to 33 times for u32, 2.2 to 2.9 for strings), `entry_at` (O(1)) and the
  fastest ascending builds of u32. It uses the least memory (8 against 13 to
  16 bytes an entry for u32) and the fewest allocations (14 against 4,381 at
  32,768). Its inserts and removes move half the array, so a
  build in random order is quadratic. At 32,768 entries random inserts take 13
  times the tree's time for u32 and 32 times for strings, and churn 26 and 52
  times. For u32 keys the crossover is between 64 and 512 entries. For string
  keys the array loses inserts and lookups from 8 entries up. Bisection over
  strings stored behind pointers is a chain of dependent loads, while the
  tree's in-node linear scan is not. That cause is not measured apart. The v1
  and v2 measurements saw the same at 4,096 settings keys (125 against 107
  ns, and the v2 crate 112 against 94).
- **A plain B-tree** (`BTreeMap`) wins every random insert, remove and churn
  from 512 entries up (at every size for strings), and string lookups at every
  size. It loses scans, `pop_first`, ascending builds of u32 and memory, and
  without counts `entry_at` is O(n).
- **What a change of representation touches** in the crate: the code that
  `codegen` emits for every map operation (`@vn2_map_insert_*`, `pop_first`
  and its tail, `get`, `remove`, `entry_at`, clone, drop and equality); the
  harness's values and printer; host places through maps (`emit_host_place`);
  and the C interface. A C host now reads a map as
  `vn2_map {data, len, cap}`, an array of entries (with `vn2_map_storage` for
  a tail), and the C tests rely on that layout. (Since 9 December 2026 a host
  reads and drops a map by accessor functions instead.) A tree needs accessor
  functions in the header. The oracle, the erased semantics and the checker do
  not depend on the representation: they see a map as a value with its facts.
- **Not decided by the data here:** how large the maps of real programs are.
  That was not measured. The phase 8 application will show it.

### The counted B+tree

Measured on 7 December 2026, as the author chose (`bplus` and `bplus_linear`
in [`maps.rs`](maps.rs)):

- **Leaves:** sorted arrays of at most 64 entries.
- **Inner nodes:** at most 32 children. Each holds the first key of every
  child but the first, and the number of entries under each child, so
  `entry_at` descends by counts.
- **Rebalancing:** a node that falls below a quarter of its maximum is merged
  with a neighbour, or shares entries with it where both would not fit in one
  node.
- **Small maps:** a map of one leaf is the flat map's sorted array.
- **In-node search:** `bplus` searches each node by bisection, and
  `bplus_linear` from its start, as `BTreeMap` does.

Before the timings, a self-test runs each tree against the flat map. It does
4n random inserts, removes, `pop_first`s, lookups and positions at 1, 70,
3,000 and 70,000 entries, then a scan and a full drain. Four deliberate
breaks each fail it: a count not kept, a wrong separator after sharing, the
wrong child chosen, and merging turned off. All four maps gave the same check
value on every operation. The run is a second one, so `flat` and `btree` were
measured again beside the trees. The first run is the one in the tables
above. Load average 5 to 6.

```sh
rustc --edition 2021 -C opt-level=3 -C codegen-units=1 experiments/collections_review/maps.rs -o maps
./maps 9 > experiments/collections_review/results/maps-bplus.csv   # about 3 min
```

**u32 keys** (ns per operation, the least in bold; bytes per entry and allocations of a random build)

| Operation | Entries | `flat` | `btree` | `bplus` | `bplus_linear` |
| --- | ---: | ---: | ---: | ---: | ---: |
| `insert_random` | 64 | 21.3 | 17.6 | 23.2 | **17.1** |
| `insert_random` | 4,096 | 140.7 | 60.0 | 55.5 | **47.5** |
| `insert_random` | 32,768 | 1,083 | 79.0 | 78.6 | **63.3** |
| `insert_ascending` | 64 | 11.8 | 11.0 | **10.6** | 17.7 |
| `insert_ascending` | 4,096 | **10.7** | 40.7 | 26.7 | 45.0 |
| `insert_ascending` | 32,768 | **15.0** | 47.9 | 37.8 | 53.7 |
| `get` | 64 | **3.7** | 5.3 | 3.9 | 12.7 |
| `get` | 4,096 | **26.2** | 41.6 | 33.2 | 35.9 |
| `get` | 32,768 | **40.5** | 61.1 | 46.3 | 55.9 |
| `scan` | 64 | **0.14** | 0.58 | **0.14** | **0.14** |
| `scan` | 4,096 | **0.16** | 0.75 | 0.18 | 0.19 |
| `scan` | 32,768 | **0.16** | 2.2 | 0.29 | 0.28 |
| `pop_first` | 64 | **0.65** | 17.3 | 7.8 | 7.5 |
| `pop_first` | 4,096 | **0.67** | 20.9 | 17.1 | 13.5 |
| `pop_first` | 32,768 | **0.75** | 22.2 | 20.4 | 17.0 |
| `remove_random` | 64 | 16.8 | 20.1 | 18.7 | **11.6** |
| `remove_random` | 4,096 | 140.5 | 65.0 | 52.1 | **45.3** |
| `remove_random` | 32,768 | 1,086 | 87.6 | 78.3 | **64.2** |
| `entry_at` | 64 | **0.56** | 32.9 | 1.7 | 1.5 |
| `entry_at` | 4,096 | **0.63** | 2,110 | 15.3 | 15.4 |
| `entry_at` | 32,768 | **0.77** | 32,068 | 29.1 | 27.4 |
| `churn` | 64 | 49.0 | **34.5** | 43.3 | 35.5 |
| `churn` | 4,096 | 517.8 | 132.8 | 122.9 | **101.7** |
| `churn` | 32,768 | 4,426 | 174.9 | 179.9 | **142.2** |
| bytes per entry | 64 | 8 | 14 | 8 | 8 |
| bytes per entry | 4,096 | 8 | 15 | 15 | 15 |
| bytes per entry | 32,768 | 8 | 15 | 15 | 15 |
| allocations to build | 64 | 5 | 8 | 5 | 5 |
| allocations to build | 4,096 | 11 | 546 | 141 | 141 |
| allocations to build | 32,768 | 14 | 4,381 | 973 | 973 |

**string keys** (same columns; bytes include the 33 bytes of each key's text)

| Operation | Entries | `flat` | `btree` | `bplus` | `bplus_linear` |
| --- | ---: | ---: | ---: | ---: | ---: |
| `insert_random` | 64 | 67.0 | **28.3** | 68.2 | 56.5 |
| `insert_random` | 4,096 | 607.8 | **118.6** | 228.4 | 150.9 |
| `insert_random` | 32,768 | 4,894 | **166.2** | 302.0 | 199.2 |
| `insert_ascending` | 64 | 43.2 | **31.9** | 43.5 | 69.0 |
| `insert_ascending` | 4,096 | **83.9** | 85.2 | 135.1 | 162.5 |
| `insert_ascending` | 32,768 | 113.2 | **102.2** | 186.8 | 204.2 |
| `get` | 64 | 32.8 | **19.0** | 33.8 | 68.0 |
| `get` | 4,096 | 137.8 | **100.7** | 185.8 | 135.4 |
| `get` | 32,768 | 217.1 | **154.9** | 262.6 | 185.6 |
| `scan` | 64 | 0.26 | 0.65 | **0.24** | **0.24** |
| `scan` | 4,096 | **0.23** | 1.6 | 0.65 | 0.64 |
| `scan` | 32,768 | **0.39** | 2.5 | 0.63 | 0.64 |
| `pop_first` | 64 | **10.2** | 29.6 | 26.4 | 26.4 |
| `pop_first` | 4,096 | **14.9** | 39.8 | 46.4 | 46.5 |
| `pop_first` | 32,768 | **20.5** | 44.8 | 47.3 | 50.2 |
| `remove_random` | 64 | 66.6 | **39.4** | 70.1 | 58.6 |
| `remove_random` | 4,096 | 579.8 | **129.8** | 226.1 | 135.2 |
| `remove_random` | 32,768 | 5,058 | **171.3** | 334.1 | 178.0 |
| `entry_at` | 64 | **0.58** | 33.5 | 1.7 | 1.7 |
| `entry_at` | 4,096 | **0.63** | 2,393 | 15.1 | 15.2 |
| `entry_at` | 32,768 | **0.91** | 33,152 | 28.4 | 28.9 |
| `churn` | 64 | 189.9 | **73.6** | 187.9 | 137.7 |
| `churn` | 4,096 | 2,080 | **275.4** | 529.1 | 336.4 |
| `churn` | 32,768 | 19,267 | **380.1** | 740.4 | 448.1 |
| bytes per entry | 64 | 65 | 74 | 65 | 65 |
| bytes per entry | 4,096 | 65 | 77 | 86 | 86 |
| bytes per entry | 32,768 | 65 | 77 | 84 | 84 |
| allocations to build | 64 | 5 | 8 | 5 | 5 |
| allocations to build | 4,096 | 11 | 546 | 234 | 234 |
| allocations to build | 32,768 | 14 | 4,381 | 1,712 | 1,712 |

What the counted B+tree does, at 4,096 and 32,768 entries:

- **Random inserts, removes and churn are no longer quadratic.** For u32
  keys, `bplus_linear` takes 0.70 to 0.81 times `BTreeMap`'s time. That is 3
  to 31 times less than the sorted array. For the string keys it takes 1.04 to
  1.27 times `BTreeMap`'s time, and 4 to 43 times less than the array.
  Searched by bisection (`bplus`), string keys take 1.7 to 2.0 times
  `BTreeMap`'s time. Leaf size is not what matters there: leaves of 16, 32 and
  128 (3 trials each, separate builds) changed no string result consistently.
  In a leaf, bisection over keys stored behind pointers is a chain of
  dependent loads, as for the sorted array. Linear search removes most of
  that cost.
- **Scans stay close to the array's.** They take 1.1 to 1.8 times the array's
  time for u32 and 1.6 to 2.8 times for strings, and are 2.5 to 8 times faster
  than `BTreeMap`'s. These scans walk the tree natively, which a Villanelle
  program cannot do: it walks a map by `entry_at` at each position ("Walks
  by position" below).
- **`entry_at` is O(log n),** at 15 to 29 ns, against 0.6 to 0.9 ns in the
  array and 2,110 to 33,152 ns in `BTreeMap`, which walks the entries.
- **`get`** takes 1.14 to 1.27 times the array's time for u32 by bisection,
  and 0.76 to 0.80 times `BTreeMap`'s. For strings it takes 1.20 to 1.34 times
  `BTreeMap`'s with linear search. At one leaf (64 entries), string lookups
  are 34 ns by bisection and 68 by linear search, against 19 in `BTreeMap`.
  This holds for the array of today too: its small nodes win string lookups.
- **`pop_first`** takes 13.5 to 20 ns for u32, as `BTreeMap` does, against
  the array's 0.7: this leaf shifts its entries. A leaf could keep the
  array's tail (2 December), which would make it O(1) again. That is not
  measured.
- **Memory:** 15 bytes an entry for u32 (the array 8, `BTreeMap` 15) and 84
  to 86 for strings (65 and 77). It makes 973 allocations to build 32,768
  entries (the array 14, `BTreeMap` 4,381). The prototype allocates each leaf
  separately and gives it room for 65 entries. A map of up to 64 entries uses
  the array's memory and makes its allocations.

### Walks by position

The scans above walk each structure natively, through its own iterator. A
Villanelle program cannot: the core reads a map in order only by `entry_at`
at positions 0, 1, 2 and on (the library's `traversal.entry_at` does just
that), and has no iterator. On the counted tree each of those positions
descends from the root by counts. This was measured on 8 December 2026,
after the author's choice below, as the operation `walk` of
[`maps.rs`](maps.rs): `entry_at` at every position in order, per position.
`BTreeMap` is left out, since its `entry_at` walks the entries. A fifth map,
`bplus_finger`, is `bplus` with a finger. The tree keeps the leaf that
`entry_at` reached last and the position of its first entry, so that
`entry_at` of a position in that leaf reads it directly, and it forgets the
finger at every insert, remove and `pop_first`. The self-test runs it
against the flat map with stretches of up to 80 consecutive positions
between changes. Three deliberate breaks each fail it: the finger kept
after an insert, kept after a `pop_first`, and one position past its leaf.
Two runs, of 9 and 15 trials, at load averages of 12 to 23
([results](results/maps-walk.csv), the second):

```sh
./maps 15 walk entry_at > experiments/collections_review/results/maps-walk.csv
```

| Operation | Key | Entries | `flat` | `bplus` | `bplus_finger` |
| --- | --- | ---: | ---: | ---: | ---: |
| `walk` | u32 | 512 | 0.56 | 9.44 | 1.14 |
| `walk` | u32 | 4,096 | 0.80 | 23.18 | 1.88 |
| `walk` | u32 | 32,768 | 0.80 | 27.12 | 2.21 |
| `walk` | string | 512 | 0.62 | 8.98 | 1.13 |
| `walk` | string | 4,096 | 0.53 | 14.97 | 1.20 |
| `walk` | string | 32,768 | 0.95 | 34.30 | 2.89 |
| `entry_at` | u32 | 4,096 | 1.06 | 28.75 | 20.83 |
| `entry_at` | u32 | 32,768 | 1.45 | 53.52 | 50.76 |
| `entry_at` | string | 4,096 | 1.00 | 26.04 | 19.62 |
| `entry_at` | string | 32,768 | 1.34 | 42.80 | 43.38 |

Without a finger a walk takes 9 to 55 ns a position past one leaf (both
runs), 15 to 59 times the array. With it a walk takes 0.05 to 0.13 times
that, 1.0 to 2.9 ns a position. A random `entry_at` took 0.61 to 1.01
times the time without a finger in the second run. In the first run one
case, string keys at 32,768 entries, took 1.58 times, and the rest 0.61 to
0.90.

The finger is a write behind the shared borrow that `entry_at` takes. No
program observes it, and the oracle, the erased semantics and the checker
do not change. It is safe while the tasks of a run share one thread, as
they do now; tasks that run in parallel would need one per thread, or an
atomic one. The author chose it on 8 December 2026. It lives in the root
node of a tree, not in the map value, and a map of one leaf has none.

The author chose on 7 December 2026 to adopt it, once phase 5 Numbers is in
the crate (plan, phase 5). The recommendation was to adopt the counted B+tree
for `k ⇀ v`, with leaves of 64. Its in-node search would be chosen per key type when the crate
implements it, and measured there again: bisection gave the best lookups for
keys held in the entry, and linear search the best updates. Measured in the
crate on 9 December 2026 (`experiments/ordered_maps`, "The counted B+tree in
compiled code"), linear search gave the faster inserts for both key types and
the faster lookups at 4,096 and 32,768 entries, and bisection the faster
lookups only near 512, so the author chose linear search for every type of
key. Its `pop_first`
would keep the array's tail. With the accessor functions the author chose,
the C interface stops depending on the layout. The checker, the oracle and
the erased semantics do not change. The work is in `codegen`, the harness and
the C header, and is planned after phase 5 Numbers.

### How the crate will hold it (design, 8 December 2026)

This is the design for compiled code, written before the code. Its first step,
the trees of the native harness, is in the crate since 8 December 2026 (oracle
section 16.45); of the second, the accessor functions of the C interface are
in the crate since 9 December 2026 (oracle section 16.46), and so are trees
in programs with the author's order (oracle section 16.47). It decides only
what the author's choices
leave open, and changes no program's meaning. The oracle, the erased semantics
and the checker do not change.

- **The map value stays `{data, len, cap}`.** `len` is always the number of
  entries, so `len(m)` is unchanged. A tree is marked by `cap` holding the
  tail bit alone. A tail always has an offset of at least one, because
  `pop_first` moves it one entry on, so no array has that `cap`. Then `data`
  is the root node. Any other `cap` is today's sorted array: its own buffer,
  storage of the host, or a tail. That covers a map of one leaf, and also a
  longer array that a host or the harness gives, which stays valid.
- **A node** holds the finger (the data of the leaf `entry_at` reached last,
  the position of its first entry and its length). It also holds its number
  of children, its separators, and three parallel arrays: each child's
  `data`, number of entries (the count) and `cap`, as a map value. A child
  is a node where its `cap` is the marker, or else a leaf. Each array has
  room for one child more than the most, which a node uses while it splits.
  Only the root's finger is ever set, and every insert, remove and
  `pop_first` clears it.
- **A leaf** is a sorted array of entries in storage for 64 of them. Its
  `cap` is that of its own buffer, or a tail's. `pop_first` makes the first
  leaf a tail, so it stays O(1), as the array's does. A leaf that needs room
  at its end first moves a tail to the front of its storage.
- **Separators** are copies of keys. A key that owns storage is cloned into
  one and dropped with it, since a key can leave its leaf while its
  separator still bounds the leaf.
- **Growth and shrinking.** Adding a key to an array of 64 entries or more
  makes it a tree, with leaves at least half full under nodes at least half
  full. A root of one child gives way to it. A tree whose root holds one leaf
  is an array again.
- **The code** is one LLVM template for the tree, `codegen/map_tree.ll`,
  instantiated for each map type. Hooks emitted by the crate copy and drop a
  key, and ask a run's capacity. The array's helpers stay as they are, and
  the tree's call them for a map that is an array. The helpers that read a
  map in order (equality, the printer of the harness) do so through
  `entry_at`, so two maps of different shapes compare by their entries. A
  copy and a release walk the nodes.
- **Tests.** The native harness uses an order of its own: leaves of 4 and
  nodes of 4, the fewest half of either. Then every native test and every
  native campaign that makes a map of five entries makes a tree, and both
  merging and sharing happen. The author's order (64, 32 and a quarter) is
  that of a program and of the C interface.
- **The C interface.** A host gives a map as a sorted array of its entries,
  as before, and reads and drops one that the module gives it only through
  the functions of its type: `vn2_map_<k>_<v>_entry_at(m, position)` and
  `vn2_map_<k>_<v>_drop(m)`, with the entry type `vn2_map_<k>_<v>_entry`
  (oracle section 16.46). In the crate since 9 December 2026.
- **In two steps.** In the first, only the harness builds trees, and a
  program's code is unchanged. In the second, programs build them too, and C
  hosts read a map through accessor functions. The C tests and the
  `ordered_maps` driver, which read the array's layout today, move to the
  accessors then. The kernels are measured against Rust before that step is
  pushed. Both steps are in the crate since 9 December 2026.

## 3. Sequences

**Recommendation: no change.** Keep the flat vector, with the O(1) `take` and
`pop_first` tails of 2 December. It is within 1.2 times Rust's `Vec` on the
phase 4 kernels where the algorithm is the same. v1 measured a relaxed radix
balanced tree on this workload (`sequence_storage` and
`collections-and-algorithms.md`). The tree won only on rearranging large
batches: 296 against 1,906 µs for 128 splits of 65,536 records. The flat
vector led on append, scans and random access. The 1.24 to 1.33 times of the
corpus library's rotation against the same algorithm in Rust is a gap of the
compiler, not of the representation (review, RB6). No new measurement was
made for this choice.

## Questions for the author

Answered on 7 December 2026: the recommendation of each (above).

1. The library's sort. Powersort (recommended)? Or keep the natural merge,
   or meet the exit with the 40-line `corpus` merge, or port driftsort?
2. The phase 5 exit's "about 40 lines". Measure the library sort against the
   same algorithm in Rust instead, as phase 4 did, keeping the gap to
   driftsort recorded (recommended)? Or keep the wording?
3. The map. Build and measure a counted B+tree with array leaves against
   these workloads before deciding (recommended)? Or keep the sorted array
   and record its quadratic builds, or adopt a plain counted B-tree?
4. If the map's representation changes: give C hosts accessor functions
   (recommended), or keep the array layout in the C interface for maps that
   fit in one leaf?
