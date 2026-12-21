# Which tube goes next?

A change in a single tube can change which client gets a job
next. The answer must also survive moving the last tube into
the gap left by a departing one. This study compares how to
find that answer. It uses Villanelle's queue directory, real
queue entries and synthetic heads, with at most one job per
queue. It measures neither requests on sockets nor whole jobs.

## Which answers count

Upstream [chooses a ready job][choose] from tubes with a waiter,
skipping pauses and releasing **all** expired pauses. The comparison
is by priority, then [job ID][jobs]. For [delayed jobs][tick] it
looks across *all* tubes, even paused ones. The first tube in
listing order wins an equal deadline. Within one tube an equal
deadline goes to the smaller ID. So a slot number alone cannot
break all ties. The study also returns the next pause deadline,
breaking ties by listing position for a reproducible order.

[choose]: https://github.com/beanstalkd/beanstalkd/blob/25085c5f090031fd7110613a77fd6f816681d801/prot.c#L429-L501
[jobs]: https://github.com/beanstalkd/beanstalkd/blob/25085c5f090031fd7110613a77fd6f816681d801/job.c#L175-L194
[tick]: https://github.com/beanstalkd/beanstalkd/blob/25085c5f090031fd7110613a77fd6f816681d801/prot.c#L2142-L2191

- [Scan](scan.rails) reads all live tubes in listing order.
  It can answer three questions in one pass.
- [Saved winners](cache.rails) update a known winner directly
  if its key improves. A lost or worsened winner can make the
  next query walk all tubes. Saving the first element is also
  useful in [ordered trees][first]. This candidate stores only
  those winners, with no second ordering behind them.
- [Indexed heaps](index.rails) keep three minima. Each has a
  position for every slot and a 24-byte entry for every member
  on a 64-bit target. A key change removes the old entry and
  inserts its replacement. Both operations take [logarithmic
  time][queue]. Reading a minimum takes constant time. A change
  in listing order updates the moved tube too.

[first]: https://docs.kernel.org/core-api/rbtree.html#cached-rbtrees
[queue]: https://algs4.cs.princeton.edu/code/javadoc/edu/princeton/cs/algs4/IndexMinPQ.html

## Measured results

Each pair below gives two medians in µs for 1,024 events in
Villanelle. Population, shrinking the initial set, the final
inventory and cleanup are outside this first timing window.
The [primary](results) and [small](results/small) tables include
the corresponding optimized Rust times and a second window
that includes those four costs. Neither window includes input
decoding, process launch or output.

| Live tubes | Events | Scan | Saved | Indexed |
|---:|---|---:|---:|---:|
| 1 | Change ready winner | 14.5 / 14.5 | 20.0 / 19.9 | 19.0 / 19.0 |
| 2 | Change ready winner | 18.1 / 17.9 | 23.0 / 22.8 | 19.9 / 19.8 |
| 2 | Inspect only | 16.3 / 16.8 | 8.2 / 8.1 | 6.7 / 6.6 |
| 3 | Change ready winner | 22.5 / 22.9 | 29.7 / 29.5 | 20.8 / 21.1 |
| 1,024 | Change ready winner | 4,427.3 / 4,433.3 | 4,572.7 / 4,486.0 | 64.7 / 65.0 |
| 4,096 | Replace 256 tubes and update jobs | 24,439.3 / 24,828.7 | 170.7 / 169.0 | 193.7 / 196.7 |
| 64 after 4,096 | Mixed | 427.7 / 422.7 | 60.3 / 62.0 | 40.0 / 39.7 |
| 1 after 4,096 | Mixed | 15.2 / 14.8 | 16.5 / 16.1 | 20.0 / 20.3 |

Indexed heaps were fastest on 76 and 77 of 103 primary cases.
There was one tie in each run. With setup and cleanup included
they won 58 in each. Saved winners led in all 12 replacement
cases in both runs. Scanning led in six of seven steady cases
at one tube, five of eight at two and none at three. At two
tubes inspection alone favours indexing enough to bring the
geometric mean of indexed time divided by scan time below one
(0.988 and 0.975). The event mix matters.

The mixed case with 64 survivors started with 871,087 live
requested bytes in the scan and saved versions. Indexing kept
1,165,999. Three position vectors and two heaps account for
the extra 294,912 bytes. The first pause added one request
for 96 bytes. The other versions made no requests during that
window. Including setup and cleanup, saved winners took 2,730
and 2,693 µs, indexed heaps 3,102 and 3,095 µs.

## Remaining costs

For indexed heaps the geometric mean of Villanelle time divided
by Rust time over the primary cases was 0.977 and 0.980 during
events and 1.143 and 1.145 for the whole run. Each case has
equal weight. These ratios hide significant differences.

- Changing the ready winner among 1,024 tubes took 55.1 and
  56.4 µs in Rust. Neither language allocated in this window.
  The [counts before optimization](results/logical.csv) show
  1,048,576 tube reads for scans, 1,049,600 for saved winners
  and 1,024 for indexing. Indexing wrote 516,096 bytes of heap
  entries and 106,496 of positions. Optimized Villanelle sift
  code uses scalar loads and stores. The [bulk probe](results/bulk.csv)
  found no bulk copies or shifts there. Rust requested 565,248
  bytes of copies and 245,760 of shifts. Neither probe measures
  memory bus traffic. A useful next test would repair a changed
  key in place, avoiding a second traversal.
- Replacing 256 of 4,096 tubes took 146.4 and 148.9 µs in Rust
  with indexing. The Villanelle version requested 7,328 bytes
  in 541 calls and Rust 7,552 in 543. At 1,024 tubes the same
  workload with indexing made 42,465 comparisons of 339,688
  bytes in Villanelle and 9,773 of 78,179 in Rust. The two
  modules shifted 277,184 and 100,272 bytes. The name lookup
  and removal paths deserve a separate comparison.

## Reproduction

The measurements used an Apple M2, Clang 21 with `-O3 -flto`
and rustc 1.97.1 with `-C opt-level=3`. The two builds of
`vn2` emitted identical LLVM. The movement probes run separately
from the timers. The bulk probe uses Clang 22 for LLVM 22 input.
Clang printed a module target override warning.

Set `UPSTREAM` to a checkout containing commit `25085c5f`,
`RELEASE` and `DEBUG` to the two compiler builds, and `CLANG22`
to the Clang 22 executable. Use a fresh directory as `OUT`.
Run from this directory.

```sh
CC=clang ./observe.sh "$UPSTREAM"
python3 -B replay.py "$RELEASE"
python3 -B measure.py "$RELEASE" "$OUT/a" --seed 1
python3 -B measure.py "$DEBUG" "$OUT/b" --seed 2
python3 -B compare.py "$OUT/a" "$OUT/b" "$OUT/main"
python3 -B measure.py "$RELEASE" "$OUT/c" --small --seed 3 --repetitions 11
python3 -B measure.py "$RELEASE" "$OUT/d" --small --seed 4 --repetitions 11
python3 -B compare.py --small "$OUT/c" "$OUT/d" "$OUT/main/small"
python3 -B report.py "$OUT/main"
python3 -B movement.py "$RELEASE" "$OUT/main/logical.csv"
python3 -B bulk.py "$RELEASE" "$OUT/main/logical.csv" "$OUT/main/bulk.csv" --clang "$CLANG22"
```

[Replay](replay.py) checks the selected slots, ranks and tie
keys after each event through a running digest, and the final
inventory through a second digest. Modes include reads, changing
winners, sparse work, a hot first tube, pauses released in
groups, replacement and mixed updates. The drivers run in
shuffled order. Exclude one warm-up round, then take the
median of 13 rounds. Divide each round by the number of
repetitions, three for the primary cases and eleven for the
small set. The audits reconstruct both shuffles and all 4,560
medians. Run `python3 -B report.py` without arguments to
summarize the retained tables.
