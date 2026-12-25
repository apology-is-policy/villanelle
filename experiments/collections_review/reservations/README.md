# The next reservation deadline

A connection can hold several jobs from different tubes. Upstream
[conn.c](https://github.com/beanstalkd/beanstalkd/blob/25085c5f/conn.c#L158-L204)
appends each reservation to a list. A scan keeps the first job at
the minimum deadline. A touch changes its deadline and
[invalidates the cache](https://github.com/beanstalkd/beanstalkd/blob/25085c5f/prot.c#L734-L742).
On disconnect the server [returns the jobs in reservation order](https://github.com/beanstalkd/beanstalkd/blob/25085c5f/prot.c#L570-L582).
Job IDs and slot numbers cannot give that order.

## Three implementations

All three store the deadline and a next link for each held job. They
start with a fixed set of jobs in a circular list. Each poll observes
the slot and deadline of the earliest job. The final traversal observes
every slot and deadline in reservation order.

- **Rescan** follows upstream. A touch invalidates the remembered
  minimum. The next poll walks the list.
- **Cached** keeps the minimum on a touch of any other job. This works
  because each touch here can only move that job's deadline later or
  leave it alone. A touch of the minimum still costs a full scan.
- **Indexed** uses the [library heap](../../../v2/library/heap.rails)
  with the reservation sequence number as the second key. A touch
  removes the slot and reinserts it at its new deadline with the old
  sequence number. The heap root gives the next deadline. Touches
  cost logarithmic time even if they always hit the earliest job.

The server already has a position and two links for each allocated
slot. A held job is neither buried nor in a tube heap, so the port can
reuse that space. The indexed version still needs a 24-byte entry per
place in the connection's heap on a 64-bit machine. The experiment
allocates a position vector of its own for this version.

The author chose the indexed heap on 18 December 2026. Reuse the
two links in each held slot to preserve disconnect order. The
measurement above does not include disconnects.

## Reproduce

From the repository root with `vn2` at `4fa8a0e3`:

```sh
d=experiments/collections_review/reservations
python3 -B experiments/check_realloc.py
python3 -B "$d/probe.py" "$VN2"
python3 -B "$d/measure.py" "$VN2" "$RESULTS"
python3 -B "$d/movement.py" "$VN2" "$RESULTS"
```

The [probe](probe.py) compares both interpreters on 125 runs. Twelve
are in the kernel, including a bad stride that repeats a slot before
visiting the whole list. Another 108 compare generated traces to a
Python heap with lazy deletion. The heap library only asks whether
a comparison gives `before`. Returning `equal` instead of `after`
survived those tests. Five more cases check the comparison directly.
All twelve deliberate changes then failed a case.

Each timed call builds the structures, performs 4,096 polls and walks
the final list. The variants touch a pseudorandom slot every sixteenth
poll (0), a pseudorandom slot every poll (1), or the current earliest
job every poll (2). Deadlines are offsets from a common future epoch.
The initial offset is one plus the slot number modulo seven. A touch
adds one plus the poll number divided by three, rounded down, to
that slot's initial offset. This makes ties frequent. Stride 1 visits
consecutive slots, stride 17 scatters the visits within the vector.

The [harness](../../v2_measure.py) checks the first checksum and the
sum of all calls against the Python model, including the counted
builds. It shuffles the cases and languages in each of 13 rounds,
four calls per sample, excluding the first round. Timers omit process
launch, input generation and printing. Allocation counting runs
separately. The checks cover no network, clock, job bodies, insertions
during the trace or server throughput.

## Measurements

On an Apple M2, Clang 21 with `-O3 -flto` and rustc 1.97.1 with
`-C opt-level=3`, 17 December 2026 UTC. The previous compiler and
the checker at `4fa8a0e3` emitted identical LLVM IR. The runs agreed
on all allocation and movement rows and on the fastest layout for
each input, counting a tie at the low end. The table gives median
microseconds per call in the repeat run. The [summary](results/summary.csv)
includes Rust, requests and peak bytes for all 54 cases. The
[trials](results/trials.csv) include the excluded first round.

| Held | Stride | Touch | Rescan | Cached | Indexed |
| ---: | ---: | --- | ---: | ---: | ---: |
| 1 | 1 | one in 16 | 7.500 | 7.500 | 7.625 |
| 1 | 1 | random | 9.750 | 10.000 | 12.000 |
| 1 | 1 | earliest | 26.750 | 26.750 | 10.750 |
| 8 | 1 | one in 16 | 7.750 | 7.500 | 8.500 |
| 8 | 1 | random | 33.000 | 15.750 | 60.250 |
| 8 | 1 | earliest | 101.500 | 101.500 | 60.750 |
| 64 | 1 | one in 16 | 40.250 | 8.500 | 10.250 |
| 64 | 1 | random | 423.125 | 17.000 | 62.875 |
| 64 | 1 | earliest | 566.500 | 553.875 | 149.125 |
| 64 | 17 | one in 16 | 41.250 | 8.500 | 10.375 |
| 64 | 17 | random | 420.500 | 17.375 | 63.500 |
| 64 | 17 | earliest | 559.125 | 559.500 | 146.750 |
| 1024 | 1 | one in 16 | 477.500 | 12.000 | 18.750 |
| 1024 | 1 | random | 7,836.500 | 21.500 | 74.250 |
| 1024 | 1 | earliest | 8,326.625 | 8,335.250 | 259.625 |
| 1024 | 17 | one in 16 | 497.750 | 12.000 | 19.375 |
| 1024 | 17 | random | 8,205.125 | 19.500 | 74.125 |
| 1024 | 17 | earliest | 8,417.875 | 8,445.625 | 257.625 |

For 1,024 jobs, stride 17, touching the earliest job every time, the
two scans each read 4,194,304 rows. The heap took 257.625 µs against
208.698 µs for Rust and wrote 2,134,992 bytes of entries. It made
27 allocation requests totaling 98,112 bytes against 19 and 89,952
bytes in Rust. Both peaked at 49,152 bytes. The two scans each peaked
at 16,384 bytes. The [movement counter](results/movement.csv) counts
one traversal per call to `earliest` and the 24-byte stores into heap
storage in emitted IR, including initial insertion and both writes of
a swap. It excludes position updates, scalar writes and reallocations.
These figures are of the library's heap as it was until 25 December 2026,
when it moved an item by swaps. It holds the item since
([job queue](../job_queue/README.md)), and this study was not repeated.

The largest time ratio was 2.581 for a rescan of 1,024 jobs, stride 1,
one touch in 16. Inspect the rescan loop with `"$VN2" emit-llvm "$d/holds.rails" | clang -O3 -S -x ir - -o holds.s`.
On this target the loop loads the current best deadline through the
previous iteration's selected index and checks the next link against
the length. The next experiment is to carry the best deadline through
the loop. In the indexed case, compare removal plus insertion with
sinking the changed entry once when its deadline only moves later.
