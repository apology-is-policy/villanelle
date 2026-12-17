# Where a live job resides

The port is to use the [chosen heap](../job_queue/README.md) with
positions indexed by slot. A client identifies jobs by 64-bit ID.
After a job is deleted, a new ID can reuse its slot. Using the ID as a
vector index would let storage grow with the total number of jobs ever
created. In the [upstream server](https://github.com/beanstalkd/beanstalkd/blob/25085c5f/job.c)
`job_find` looks up the ID in a hash table. A job knows its current heap
position (`dat.h`, `struct Job`). Here the lookup uses the ordered map
already provided by Villanelle.

## Three layouts

- Inline. Map each ID directly to its job.
- Indexed. Map the ID to a slot in a vector of jobs. A lookup needs an
  additional checked index. Replacing the record keeps the slot stable.
- Boxed. Map the ID to an individually allocated job. A one-alternative
  variant holds the box so a decision can lend the contents.

The record has its ID, slot, tube number, priority, delay, time to run,
timestamps, counts and a vector owning four bytes. Its layout mirrors
the fields touched or carried through scheduling. The experiment does
not measure the heap, disk, host or server.

## Work and checks

Fill 16, 1,024, 1,025 or 8,192 jobs. Remove the oldest ID and add a new
job at the vacated slot 16,384 times. After each replacement either do
no further lookup or read four current IDs chosen from the sequence
of priorities. The IDs are consecutive, as in ordinary insertion.
Each deletion and read checks the ID and the body length. Sum the ID,
priority, slot and first byte, wrapping in 64 bits. A Python calculation
uses the fact that the slot for ID k is k modulo the depth in this
workload. It checks every result in both languages and both builds.
The measured interval includes filling and dropping, with the input
built before it. There is no waiting list of vacant slots in this
workload. Every deletion has an immediate replacement.

From the repository root, with the release `vn2` of `ea46414f`:

```sh
d=experiments/collections_review/job_directory
python3 -B "$d/measure.py" "$VN2" "$RESULTS"
python3 -B "$d/movement.py" "$VN2" "$RESULTS"
```

[The shared harness](../../v2_measure.py) builds with Clang 21
`-O3 -flto` and rustc 1.97.1 `-C opt-level=3`. On one Apple M2,
13 interleaved trials of four calls per case, first trial excluded.
Times below are medians per call in milliseconds. Each record in the
[summary](results/summary.csv) includes a second build's allocation
count, peak live and total requested bytes. The [trials](results/trials.csv)
give individual timings. The Rails scripts cover 12 small cases with
347 certificates. Rust uses the same fields, owned data and operations
with `BTreeMap` and `Vec`.

| Depth | Reads | Inline | Indexed | Boxed | Indexed Rust |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 16 | 0 | 0.837 | 0.401 | 0.760 | 0.718 |
| 16 | 4 | 1.274 | 0.882 | 1.235 | 1.221 |
| 1,024 | 0 | 1.668 | 1.046 | 1.491 | 1.249 |
| 1,024 | 4 | 3.354 | 2.701 | 2.961 | 3.832 |
| 1,025 | 0 | 1.743 | 1.076 | 1.483 | 1.261 |
| 1,025 | 4 | 3.406 | 2.673 | 2.977 | 3.854 |
| 8,192 | 0 | 2.346 | 1.730 | 2.203 | 1.852 |
| 8,192 | 4 | 5.118 | 4.137 | 4.666 | 5.431 |

## Tradeoffs

Indexed had the lowest median in all eight cases. At 8,192 jobs it
made 25,409 allocation requests for 2,510,064 bytes, with a peak of
1,099,708 bytes. Boxed made 49,973 for 3,690,576 bytes, peaking at
1,230,876. Inline made 25,397 for 5,268,240 bytes and peaked at
1,755,068. Just after vector growth, the ranking by peak changes.
At 1,025 jobs the vector took 234,560 bytes against 152,832 for boxes
and 218,176 inline. The indexed peak was 136,252 at 1,024.

The inline map took up to 1.104 times the Rust time, at depth 1,025
without additional reads. Its generated code moves blocks of key and
record pairs on removal and rebalancing. At that depth the explicit
`memmove` calls moved 55,975,936 bytes inline, 9,027,584 indexed and
13,295,616 boxed. [These counts](results/movement.csv) instrument only
the pre-optimization Rails module's explicit block transfers, excluding
allocator copies, scalar traffic and copies later introduced by LLVM.
The corresponding Rust movement was not measured.

On 17 December the author chose the indexed layout with reusable slots.
Check the ID in a slot before using a saved reference to it. A workload with bursts followed by long
quiet periods should also measure retained capacity after the peak
and the cost of the free list. These remain unmeasured.
