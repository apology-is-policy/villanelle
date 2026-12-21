# Where to keep a tube's name and state

The queue needs two orders. A job keeps the same tube number for its
lifetime. `list-tubes` fills a gap with the last name. The three
candidates use the same vector of numbers for that list and put
unused numbers on the same free list. They also follow the
[lookup rule](README.md) at 160 tubes. They differ in what a number
addresses.

| Layout | Storage per allocated slot, in bytes on this target |
| --- | --- |
| Combined | A 32-byte label and 160-byte state in one record |
| Separate | A 32-byte label in one vector and 160-byte state in another |
| Indirect | A 32-byte label and a 16-byte seat, plus a 160-byte box per live tube |

The label owns the name and holds the position in the listing.
The [workload](churn.rails) uses the application tube, with empty
job queues. [Rust](churn.rs) uses corresponding fields. Rust's
optional box takes eight bytes. Neither timing includes sockets,
a populated job heap or clients waiting on several tubes.

## The author's choice on 19 December 2026

Keep labels and scheduling states in parallel vectors. A tube keeps
one slot number until its last reference goes away. Moving the last
name into a gap in the listing changes only its listing position.
Reuse a released slot with fresh state, including the waiting cursor.
The lookup rule at 160 tubes stays in force.

The two trials below and the repeat with a copy count favour
separating the vectors on average. A combined record is simpler
to grow. The choice accepts the higher retained storage of both
inline designs when few tubes survive a burst.

## Results on 18 December 2026

Separate vectors took 3.5% and 3.0% less time than combined records
for commands alone, using the geometric mean of the 53 ratios in each
run. With setup and cleanup the advantage was 0.7% in each run.
The two layouts had the same allocation profile during every command
loop. Growth can require two calls for the separate vectors. For
64 mixed tubes the full intervals had 336 calls against 331.

Each pair below gives the two medians in microseconds per 2,048
commands. The Rust column uses separate vectors.

| Peak to live | Mix | Combined | Separate | Indirect | Rust |
| --- | --- | ---: | ---: | ---: | ---: |
| 64 | Mixed | 200.8 / 201.6 | 200.0 / 210.4 | 205.8 / 206.6 | 199.1 / 207.8 |
| 64 | Churn | 328.2 / 327.0 | 322.6 / 322.8 | 341.0 / 349.8 | 320.2 / 319.9 |
| 160 | Wide | 497.6 / 508.0 | 518.0 / 508.4 | 511.0 / 514.2 | 313.8 / 316.2 |
| 1,024 | Mixed | 285.2 / 286.8 | 281.4 / 289.8 | 290.4 / 297.0 | 211.0 / 215.9 |
| 4,096 to 64 | Mixed | 136.8 / 134.6 | 135.2 / 135.6 | 140.6 / 142.4 | 126.0 / 128.9 |

The boxes help when a burst leaves many vacant slots. After going
from 4,096 tubes to 64, the directory retained 279,231 requested
bytes against 858,815 with either inline layout. At a steady 64
the boxes held 14,399 bytes against 13,375. In the mixed loop they
made 513 allocation requests for 43,296 bytes against 257 for
2,336. The extra 256 requests are the replacement states. The
boxed directory peaked higher during the burst itself, at 1,232,428
bytes against 1,166,906. Counts include reallocations at the new
size, excluding the allocator's own storage and the input.

## Remaining cost

Separate vectors took 1.119 and 1.120 times the Rust time on
geometric average for commands, and 1.244 and 1.243 times with setup
and cleanup. They were as fast as Rust or faster for 15 and 17
of the 53 command loops. The largest command ratios were 1.65
and 1.61 at 160 wide names. The largest full ratios were 1.84 and
1.86 after shrinking 4,096 wide names to 256.

With 160 wide names, the two optimised modules request 71,419
byte comparisons in Villanelle and 31,552 in Rust. They pass
14,200,038 and 6,288,977 bytes to those calls. Requested shifts
total 287,744 and 64,944 bytes, copies 103,000 and 200,496.
Allocation counts are 519 and 541, requesting 109,691 and
112,928 bytes. The two unindexed scans at 64 wide names make
the same 89,071 byte comparisons. The generated index searches
separators and leaves linearly. A useful next experiment is to
compare linear and binary searches in that index with the same
split points and update order. Keep the first-name check and
measure the cost on short and long keys separately.

## Reproduction

Run in this directory with new paths for the output and two builds
of the same compiler. The release and debug builds emitted identical
LLVM. On the measurement target (Apple M2), clang 21 used
`-O3 -flto` and rustc 1.97.1 used `-C opt-level=3`. Input generation,
launch, output and the probes for allocation and movement are outside
the timed work. The measurements ran under variable load with the
local test runner idle. Compare the [first](results/times-1.csv)
and [second](results/times-2.csv) medians in nanoseconds and the
[allocation profiles](results/costs.csv). The raw runs also record
every trial and the tool versions.

```
python3 -B churn_measure.py "$VN2" "$FIRST" --seed 1
python3 -B churn_measure.py "$VN2_DEBUG" "$SECOND" --seed 2
python3 -B churn_compare.py "$FIRST" "$SECOND" "$EXTRACT"
python3 -B churn_report.py "$EXTRACT"
python3 -B churn_movement.py "$VN2" "$STORES"
python3 -B churn_bulk.py "$VN2" "$STORES" "$BULK" --clang "$CLANG22"
```

With no argument `churn_report.py` reads the three tables here.
Each run shuffles 636 combinations in each of 14 rounds. Each sample
averages five repetitions. Drop round zero and take the median of
the remaining 13 samples. The full window also builds the directory,
removes excess tubes, verifies the final listing and drops the state.
Every repetition contributes both digests to the check.

A mixed loop replaces 256 names and misses 256 lookups. A hit
increments the pause count. Churn replaces 1,024. The hot loop
directs 15 in 16 commands to the default tube. Wide uses the mixed
commands with 200-byte names in place of eight-byte names. The
default always keeps its seven bytes and is never replaced. With
only the default, there are misses and no replacements.

The counter builds in [oracle 16.558 and 16.559](../../../docs/v2/oracle.md)
count LLVM operations at different stages. A byte count is a length
argument. The processor can stop comparing after the first difference.
The second probe uses clang 22 to read the optimised rustc module
and optimises Villanelle separately from its C driver. Its counts
exclude scalar instructions, including stores that replaced aggregates.

## Repeat with a copy count, 19 December 2026

A job can be deleted while a copy of its payload keeps its tube
alive (oracle 16.563). The scheduling state now counts those
replies. Both implementations have the extra 32-bit field.
The Villanelle state still occupies 160 bytes on this target.

Repeat the commands above with seeds 3 and 4 and fresh result paths.
The checks again covered 8,904 timings per run, with the same
636 allocation profiles as before. All 318 rows of the earlier
movement probe were byte-identical. The release and debug builds
emitted identical LLVM to each other (466,270 bytes). The tables
above retain the earlier measurements.

| Ratio of geometric means | Seed 3 | Seed 4 |
| --- | ---: | ---: |
| Separate to combined, commands | 0.9648 | 0.9658 |
| Separate to combined, full | 0.9942 | 0.9948 |
| Separate to Rust separate, commands | 1.1172 | 1.1201 |
| Separate to Rust separate, full | 1.2469 | 1.2502 |

The largest ratio to Rust for the separate vectors was again at
160 wide names for commands alone and at 4,096 reduced to 256
wide names for the full run.
