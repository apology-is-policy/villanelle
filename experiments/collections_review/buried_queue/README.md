# Keeping buried jobs in order

Upstream [job.c](https://github.com/beanstalkd/beanstalkd/blob/25085c5f/job.c#L230-L269)
appends a buried job to a doubly linked list. The tube owns its
head. [The command handlers](https://github.com/beanstalkd/beanstalkd/blob/25085c5f/prot.c)
can take the oldest buried job, or remove one by ID for a kick,
reservation or deletion. A job that is buried a second time goes
to the back. Job ID order therefore cannot replace burial order.

The port already finds the slot given an ID. Compare the next step,
starting with that slot or the instruction to take the oldest job.

- **Dense links** use two slot numbers per directory slot. The list
  is circular. Insertion at the back and removal of a given slot take
  constant time. Storage follows the high-water mark of the directory.
- **Sparse links** keep the same two numbers in an ordered map keyed
  by slot for just the buried jobs. Looking up and changing neighbours
  takes logarithmic time. Rust uses the mutable entries of a BTreeMap.
  Rails reads each link and replaces it.
- **Ring** stores just the occupied list in a circular vector. Given
  the first entry it needs no search or block move. Given a ticket,
  it scans for its slot and slides entries on the same side of the
  wrap point. Rust uses VecDeque with an iterator search and removal.

## Reproducing the comparison

From the repository root with the release vn2 from `ea46414f`:

```sh
d=experiments/collections_review/buried_queue
python3 -B "$d/probe.py" "$VN2"
python3 -B "$d/measure.py" "$VN2" "$RESULTS"
python3 -B "$d/movement.py" "$VN2" "$RESULTS"
```

The [shared harness](../../v2_measure.py) builds with Clang 21
`-O3 -flto` and rustc 1.97.1 `-C opt-level=3`. On an Apple M2,
13 shuffled rounds, four calls per case, excluding the first round.
Each call fills a queue, makes 16,384 replacements, reads the final
list in order and drops it. Input generation, process startup and
output are outside the clock. The starting list occupies consecutive
slots, including in the low occupancy case. Jobs and their bodies,
the directory lookup, tube selection, logging and sockets are outside
this experiment. No time for the complete service follows from it.

One spare slot rotates into the list at the back after each removal.
The slot just removed becomes the next spare. Every sixteenth removal,
every removal or none is by slot. A random slot equal to the spare
selects the last slot of the active range instead. The expected
checksum folds each removed slot in sequence and then the entire
remaining list. A Python deque computes it independently. The driver
checks that the counted build releases all storage. The harness checks
the result from both builds of both languages. Eighteen smaller inputs
and outcomes are in [buried.rails](buried.rails). The probe runs
these and another 36 inputs for each layout against the deque,
then checks that eight changes each break an example.

The timing build does not use the allocation counters. After
correcting the resize counter (see the allocation accounting entry
in the [review](../../../docs/v2/review.md)), all 36 counted calls
gave the same allocation requests, peak bytes and requested bytes.
The new driver also runs in `python3 -B experiments/check_realloc.py`.

## Measurements

Median microseconds per call in the repeat run on 17 December 2026.
The winner was the same in both runs for every row. The [summary](results/summary.csv)
includes Rust, allocation requests and peak bytes for each layout.
The [trials](results/trials.csv) include the excluded first round.

| Buried | Slots | By ticket | Dense links | Sparse links | Ring |
| ---: | ---: | --- | ---: | ---: | ---: |
| 16 | 32 | none | 40.75 | 1,031 | 16.25 |
| 16 | 32 | one in 16 | 63.38 | 1,447.13 | 30.50 |
| 16 | 32 | all | 71.50 | 1,953.25 | 280.63 |
| 16 | 8,192 | none | 51.75 | 1,022.25 | 16.50 |
| 16 | 8,192 | one in 16 | 72.75 | 1,454.50 | 30.38 |
| 16 | 8,192 | all | 83.88 | 1,961.88 | 278 |
| 1,024 | 8,192 | none | 54 | 4,253 | 19.50 |
| 1,024 | 8,192 | one in 16 | 70.50 | 4,513.63 | 225 |
| 1,024 | 8,192 | all | 52.13 | 4,026.88 | 3,536.50 |
| 8,191 | 8,192 | none | 58.75 | 5,022.13 | 33.38 |
| 8,191 | 8,192 | one in 16 | 85.50 | 5,284.50 | 1,619.63 |
| 8,191 | 8,192 | all | 66.13 | 5,601 | 24,882.50 |

## Decision

Use two links per directory slot. The author chose this layout on
17 December 2026. A kick, reservation or deletion by ticket then
takes constant time after the slot lookup, even for the longest
lists. The ring won every head-only case and uses less space when
few jobs are buried. The cost of the chosen layout is two machine
words for every allocated slot even then.

## Costs and open questions

The small ring peaked at 128 bytes and the small sparse list at
384 bytes. With 8,192 slots even 16 buried jobs cost 131,072 bytes
in dense links. With 8,191 buried jobs the peaks were 65,536 bytes
for the ring, 408,960 for sparse links and 131,072 for dense links.

At the largest depth with all removals by ticket, the ring's slides
moved 338,659,216 bytes. In the mixed case they moved 21,924,696.
The sparse map moved 12,426,784 and 12,130,048 bytes respectively.
The [movement build](results/movement.csv) counts direct memcpy and
memmove calls and records the LLVM slide intrinsic separately. The
first counter omitted that intrinsic and was discarded. Dense links
store individual words. These counters omit individual stores, copies
inside the allocator, later compiler transformations and Rust traffic.

Dense links took 0.918 to 1.585 times the Rust time. The widest gap
was the small mixed case with 32 slots. Both made four allocation
requests for 960 bytes and peaked at 512 bytes. In the optimized
AArch64 code for the loop, comparisons and failure branches remain for
the chosen slot, spare, neighbours, head and tail. The next comparison
should isolate the head-only path and measure the cost of checking and
updating real records with slots spread through the directory.
