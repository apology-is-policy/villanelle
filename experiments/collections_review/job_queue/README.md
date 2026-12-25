# The ready queue of a work queue: a heap or the ordered map

A study for the port of `beanstalkd` (plan, phase 5), put to the author on
14 December 2026. It is no kernel of the exit of phase 4.

A tube of `beanstalkd` keeps its ready jobs ordered by priority and then by
id, takes the least first, and removes a ready job by its id when a client
deletes it. The original keeps a binary heap of pointers, and each job
remembers its index in the heap. The question was whether the port keeps a
heap too, or uses the language's ordered map with the priority and the id
as the key.

## What is measured

`queue.rails` has both, doing the same work (and since 15 December a
third control, for a generic heap that moves its items by exchanges, and since
24 December a fourth, for one that holds the moving item: see the last two
sections). Job `i` has the id `i` and
the priority `pris[i]`. The first `steady` jobs are inserted; every job
after them is inserted and one job is removed: the least, or at every
fourth job the job `i - steady / 2`, by its id, where it is still in the
queue. A call inserts `steady + 65,536` jobs and removes 65,536, and gives
the wrapping sum of the ids removed.

- `churn_heap`: a heap of `node {pri, id, slot}` in a vector, the key in
  the node so that a comparison reads no other storage, with the index of
  each job in a second vector. Its checks of an index read from the heap
  or from that vector cannot be proved, since the contents of a collection
  are outside the fact logic: each is a test with the alternative
  `broken`.
- `churn_map`: `key {pri, id} ⇀ usize`, with `insert`, `remove` and
  `pop_first`.

`queue.rs` has the same heap, node for node, and `BTreeMap<(u32, u64),
usize>`. `measure.py` checks the sum of every call of all four against a
heap with lazy deletion in Python, counts the allocations of one call,
and times the calls as `experiments/v2_measure.py` does (13 interleaved
trials, the first discarded, medians).

```sh
python3 -B experiments/collections_review/job_queue/measure.py VN2 \
    experiments/collections_review/job_queue/results/apple-m2
```

## Result

Apple M2, macOS, Apple clang 21.0.0, rustc 1.97.1; another project's job
was running (load 4.8). Milliseconds for one call
([summary](results/apple-m2/summary.csv)):

| Priorities | Depth | Villanelle heap | Villanelle map | Map / heap | Rust heap | `BTreeMap` | Heap / Rust | Map / `BTreeMap` |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| random | 16 | 0.84 | 2.12 | 2.53 | 0.97 | 1.65 | 0.862 | 1.284 |
| random | 1,024 | 2.14 | 1.92 | 0.89 | 2.25 | 2.84 | 0.953 | 0.676 |
| random | 65,536 | 5.89 | 11.48 | 1.95 | 6.11 | 14.71 | 0.964 | 0.781 |
| equal | 16 | 0.60 | 1.02 | 1.69 | 0.74 | 2.32 | 0.818 | 0.441 |
| equal | 1,024 | 2.87 | 5.58 | 1.94 | 3.01 | 3.85 | 0.955 | 1.451 |
| equal | 65,536 | 3.39 | 12.37 | 3.64 | 3.51 | 11.29 | 0.967 | 1.095 |

- The heap takes 0.818 to 0.967 of the time of the same heap in Rust, and
  allocates as often (20 to 32 times in a call).
- The map takes 0.89 to 3.64 times the heap's time.
- **Gaps of the library's map against `BTreeMap`**, more than 1.2 times in
  two cases: 1.284 with random priorities at depth 16, where the map is
  one sorted leaf, and 1.451 with equal priorities at depth 1,024, where
  the queue is first in, first out: the tree then allocates 2,088 times in
  a call (121 with random priorities at the same depth), a leaf for every
  30 or so insertions at the far end. Not looked into further.

One machine, under load, one compiler of each kind. No hosted runner
measured it.

## Choice

The author chose the binary heap, as the original has it, as a generic
module of the library (14 December 2026).

## The first heap of the library, by exchanges

The module was `v2/library/heap.rails` from 15 to 25 December 2026 (oracle
section 16.219), and is `swap_heap.rails` here since. Its cases are called
`swaps` in the programs now, and `library` in the results of that time. It is generic in its items and their order: a rule
implements the trait `placed`, which compares two items and gives the slot
of one, and the heap moves its items by the checked exchange `swap`, since
generic code could not ask that an item is `copy` when it was written
(review, RS1). The places
are a vector of the caller's, as `pos` is here.

`churn_swaps` in `queue.rails` does the work of `churn_heap` with it,
and has no alternative `broken` to give: what the module ensures of the
length of the heap shows the checker that a job is there to be taken.
`queue.rs` has the same module written again in Rust (`swaps`): a trait
with the two operations, the same comparisons, exchanges by `swap` and
tests of a slot against the length of the places.

```sh
python3 -B experiments/collections_review/job_queue/measure.py VN2 \
    experiments/collections_review/job_queue/results/apple-m2-library
python3 -B experiments/collections_review/job_queue/held.py \
    experiments/collections_review/job_queue/results/apple-m2-library
```

Apple M2, macOS, Apple clang 21.0.0, rustc 1.97.1; another project's job
was running (load 2.9). Milliseconds for one call
([summary](results/apple-m2-library/summary.csv)); the heap and the map
of the first table were measured again in the same session and are in
the summary:

| Priorities | Depth | Library heap | The same in Rust | Library / Rust | Study's heap | Library / study's | Library / Rust's study heap |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| random | 16 | 1.11 | 1.16 | 0.961 | 0.84 | 1.333 | 1.178 |
| random | 1,024 | 2.68 | 2.58 | 1.038 | 2.13 | 1.258 | 1.178 |
| random | 65,536 | 6.24 | 6.31 | 0.988 | 5.84 | 1.068 | 1.013 |
| equal | 16 | 0.97 | 0.98 | 0.990 | 0.59 | 1.636 | 1.286 |
| equal | 1,024 | 2.12 | 2.14 | 0.993 | 2.80 | 0.757 | 0.709 |
| equal | 65,536 | 3.61 | 3.72 | 0.970 | 3.38 | 1.067 | 1.016 |

- The library's heap takes 0.961 to 1.038 of the time of the same generic
  heap in Rust, and allocates as often (20 to 32 times in a call).
- **It takes 1.07 to 1.64 times the time of the study's own heap in five
  cases of six**, and 0.76 of it in the sixth. Against the study's heap in
  Rust it takes 1.01 to 1.29 times in those five, more than 1.2 times in
  one (1.286, equal priorities at depth 16). The study's heap is written
  for one type of item, which is `copy`: it reads the moving item once and
  holds it.
- In this session the study's heap takes 0.786 to 0.952 of its time in
  Rust, and the map 0.450 to 1.426 of `BTreeMap`'s (1.242 and 1.426 in the
  two cases of the gap above).

**What the exchanges cost, in Rust alone.** `held` in `queue.rs` is the
generic heap with the moving item held in a name and written once at each
step, which asks that an item is `Copy`. `held.py` times the three heaps
of `queue.rs` in 13 shuffled rounds of 8 calls
([medians](results/apple-m2-library/held.csv)):

| Priorities | Depth | Study's heap | Generic by `swap` | Generic, item held | Held / by `swap` |
| --- | ---: | ---: | ---: | ---: | ---: |
| random | 16 | 0.95 | 1.15 | 0.90 | 0.781 |
| random | 1,024 | 2.25 | 2.62 | 2.06 | 0.787 |
| random | 65,536 | 6.10 | 6.28 | 5.89 | 0.938 |
| equal | 16 | 0.76 | 0.99 | 0.84 | 0.847 |
| equal | 1,024 | 2.97 | 2.14 | 1.82 | 0.854 |
| equal | 65,536 | 3.54 | 3.72 | 3.27 | 0.877 |

With the item held, the generic heap takes 0.78 to 0.94 of the time it
takes by exchanges. It is then faster than the study's heap in five cases
(0.62 to 0.97 of its time) and takes 1.11 times its time in one, equal
priorities at depth 16, where it takes 1.31 times by exchanges. So in
Rust the exchange is what the generic heap pays over the study's, and a
module that could ask for `copy` items would not pay it. Villanelle had
no such bound on a type parameter then (RS1); it has one since 24 December
2026, and the last section measures that heap. Why the study's
heap is the slowest of the three with equal priorities at depth 1,024, in
Rust and in Villanelle alike, was not looked into.

One machine, under load, one compiler of each kind. No hosted runner
measured it.

## The library's heap since 25 December 2026, with its item held

An associated type takes a bound on its kind since 24 December (`type item: copy`,
[U29] of the [surface](../../../docs/v2/surface.md)). The heap was written with
that bound here, measured, and is `v2/library/heap.rails` since the author chose
it on 25 December: the moving item is read once, held in a name and written once
at each step. It has the operations of the first heap and ensures the same
lengths. `churn_held` in `queue.rails` does the work of `churn_swaps` with it,
and `held` in `queue.rs` is the same heap in Rust.

```sh
python3 -B experiments/phase_four/places.py OUT now=VN2,clang -- \
    "collections_review/job_queue:swaps random 16,held random 16,..."
python3 -B experiments/collections_review/job_queue/ratios.py
```

Eight hosted machines, Clang 18.1.3, rustc 1.97.1, each program with its code
at four places ([medians](results/hosted-held)): three EPYC 9V74 and one
EPYC 9V45 (x86-64), three Neoverse-N2 and one Neoverse-V3 (arm64). The time
with the item held, divided by the time by exchanges, both in Villanelle:

| Priorities | Depth | EPYC 9V74 | EPYC 9V45 | Neoverse-N2 | Neoverse-V3 |
| --- | ---: | ---: | ---: | ---: | ---: |
| random | 16 | 0.41 | 0.37 | 0.84 | 0.76 |
| random | 1,024 | 0.49 | 0.49 | 0.81 | 0.72 |
| random | 65,536 | 0.89 | 0.91 | 0.91 | 0.86 |
| equal | 16 | 0.52 | 0.53 | 0.85 | 0.67 |
| equal | 1,024 | 0.90 | 1.05 | 0.87 | 0.84 |
| equal | 65,536 | 0.90 | 0.99 | 0.90 | 0.86 |

- **Holding the item takes 0.37 to 0.99 of the time**, but for one case on one
  machine, where it takes 1.05 times. The gain is largest in a small heap on
  x86-64, where the exchanges take 2.0 to 2.7 times as long with random
  priorities. Rust gains as much or more there (0.31 to 0.34).
- Against the same heap in Rust it takes 0.61 to 1.06 times the time, and it
  allocates as often.
- Against the study's heap, which is written for one type of item, it takes
  0.96 to 1.20 times the time. By exchanges it is 0.98 to 2.71.
- Why an exchange costs so much more on x86-64 was not looked into.

On an Apple M2 (macOS, Apple clang 21.0.0, rustc 1.97.1, load 3.7 on eight processors, the code at one place,
[summary](results/apple-m2-held/summary.csv)), milliseconds for one call with the item held, and that time divided by three
others:

| Priorities | Depth | Item held | By exchanges | The same in Rust | Study's heap |
| --- | ---: | ---: | ---: | ---: | ---: |
| random | 16 | 1.01 | 0.88 | 1.15 | 1.22 |
| random | 1,024 | 2.04 | 0.78 | 0.99 | 0.96 |
| random | 65,536 | 5.69 | 0.90 | 0.98 | 0.98 |
| equal | 16 | 0.85 | 0.89 | 1.01 | 1.46 |
| equal | 1,024 | 1.73 | 0.83 | 0.95 | 0.62 |
| equal | 65,536 | 3.15 | 0.86 | 0.97 | 0.94 |

It takes 0.78 to 0.90 of the time by exchanges, less in every case, and 0.95 to 1.15 times that of the same heap in Rust. Against the study's
heap the spread is wider than on the hosted machines, 0.62 to 1.46, and lies with equal priorities. The code was at one
place alone, and the cause was not looked into.

What it gives up: a heap of texts, of vectors or of resources. Such items stay
in a vector of their own, with their index in the heap. The four rules for
the heap in this repository (three in the port of `beanstalkd` and one in
[reservations](../reservations/README.md)) all have a `copy struct` as item.

**The author chose this heap for the library on 25 December 2026**, over the
first one and over two modules, one for each kind of item (oracle section
16.666).
