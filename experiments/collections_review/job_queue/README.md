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

`queue.rails` has both, doing the same work. Job `i` has the id `i` and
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
module of the library (14 December 2026). It is not written yet:
`queue.rails` is the study's own heap.
