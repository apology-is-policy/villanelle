# Cost of publishing a queue log record

Use a checkout with the history of the writer, including the direct
version in section 16.406 of the oracle. From the repository root, set
`VN2` to the compiled checker and choose an output directory outside
the checkout.

```sh
python3 -B experiments/queue_log/measure.py "$VN2" "$OUT" --probe
python3 -B experiments/queue_log/measure.py "$VN2" "$OUT/first"
python3 -B experiments/queue_log/measure.py "$VN2" "$OUT/second"
```

The original probe in section 16.410 reported

```text
1 files checked, 649 certificates validated, 0 failures
1 files, 26 runs, 26 of them compared with the erased semantics, 0 failures
40 files. Each byte, each write count and the borrowed payload agreed.
```

Each original timed run reported

```text
20 cases, 13 rounds. Every record and byte count agreed.
```

## What is timed

Both encoders validate the input, encode the little-endian fields and
call the same C writer. A short update changes the priority and burial
counts of job 1. Its initial full record is outside the timer. Full
records have increasing IDs and priorities and name the default tube.
Both paths keep the payload in its original buffer. No file sync is
requested. The timer excludes startup, zero filling, the version word,
rejection checks, close, reading the file back and output.

The guarded writer starts with an impossible length and replaces one
byte using `pwrite` after the `writev`. The direct writer is the earlier
Git blob named in `measure.py`. Use that reference only for completed
writes. Section 16.408 shows why a stopped process can lose a job with it.

Every file is compared byte for byte with Python's independent encoding,
including padding, the last trailer and the trimmed length. Each driver
also checks 13 invalid inputs and the two no-space outcomes. The separate
counted build observes returned transfer sizes and the payload pointer
in `writev`. It counts heap requests, live bytes and the sizes of explicit
Villanelle copy and move calls before optimization. It does not measure
copies internal to the allocator or kernel, or ordinary field stores.

## Results on 18 December 2026

Native AArch64, 64-bit indices, Clang 21 at `-O3` and rustc 1.97.1 at
`-C opt-level=3`. Both encoders use a separate compilation unit and the
same typed call boundary. For each workload the four combinations run
in shuffled order. Round zero is discarded. The table gives both medians
in nanoseconds per record. The two CSV files give ranges and counters.

| Record | Records per file timed | Direct V2 | Direct Rust | Guarded V2 | Guarded Rust |
| --- | ---: | ---: | ---: | ---: | ---: |
| Short | 4,096 | 1,465 / 1,459 | 1,232 / 1,235 | 2,617 / 2,620 | 2,403 / 2,386 |
| Full, empty | 4,096 | 1,528 / 1,529 | 1,279 / 1,270 | 2,726 / 2,702 | 2,439 / 2,433 |
| Full, 4 bytes | 4,096 | 1,551 / 1,571 | 1,320 / 1,307 | 2,752 / 2,698 | 2,471 / 2,463 |
| Full, 1,024 bytes | 2,048 | 1,571 / 1,577 | 1,332 / 1,322 | 2,774 / 2,741 | 2,512 / 2,464 |
| Full, 65,535 bytes | 64 | 5,594 / 4,125 | 4,906 / 3,859 | 7,328 / 5,422 | 6,406 / 4,875 |

For the first four workloads the extra write cost V2 1.13 to 1.20 µs.
With the guard, V2 took 214 to 287 ns more than Rust in those cases.
The two runs varied more for large payloads. These are unsynced file
operations. The results say nothing about server throughput or survival
of a power failure.

A short record sent 84 bytes directly and 85 with the guard. For a full
record the counts were 93 and 94 plus the payload size. Every payload
byte came from the original buffer. The explicit copy and move counters
were zero. V2 requested 252 bytes in six allocations per header, with
128 live at peak. Rust used a 284-byte local array and no heap allocation.

To inspect the growth path, run

```sh
"$VN2" emit-llvm v2/tests/beanstalkd/log_append.rails --usize 64 > "$OUT/header.ll"
clang -O3 -Wno-override-module -S "$OUT/header.ll" -o "$OUT/header.s"
```

The optimized update still allocates the four-byte prefix. The field
writer uses the vector growth helper and the caller frees the result
after the host returns. The next experiment reuses the header
across records with the same guard.

## Reusing a header

The same commands now include a third set of results for the
Villanelle encoder with one header per file, named `reuse`. Its first
allocation and the final free are inside the timer. The counter build
checks one record and the entire workload separately. It checks that
the heap requests repeat for a fresh header and stay at the cost of
one header for the retained one. The cold counters keep their original
column names and the whole run has the prefix `batch_`.

The extended probe printed

```text
1 files checked, 680 certificates validated, 0 failures
1 files, 26 runs, 26 of them compared with the erased semantics, 0 failures
guarded villanelle full 4 18 128 756 0 0 3 3 294 12
guarded reuse full 4 6 128 252 0 0 3 3 294 12
guarded rust full 4 0 0 0 0 0 3 3 294 12
90 files. Bytes, writes, borrowing and heap counts agreed.
```

These three lines give the results for three records of four payload
bytes each. After the payload size come heap calls, peak live bytes,
requested bytes, explicit copy and move bytes, then counts of
`writev` and `pwrite`, bytes transferred and bytes borrowed from the
payload. The same allocation counts held at all five sizes and with
the direct writer as well. Rust used no heap storage.

The assembly command above shows a single length test and a store
of zero in `vn2_call_log_frame__clear`. The byte removal loop
disappears at `-O3`.

## Timings with a retained header, 18 December 2026

The two extended runs used the machine settings above with all six
combinations interleaved. Each reported

```text
30 cases, 13 rounds. Every record and byte count agreed.
```

From `experiments/queue_log`, check the counters and print the two
sets of medians with

```sh
python3 -B compare.py reuse-first.csv reuse-second.csv
```

For the guarded writer the results below give paired medians in
nanoseconds per record. Each comparison is within one run. Ranges
and the earlier direct writer are in [the first](reuse-first.csv)
and [the second](reuse-second.csv) summary.

| Record | Fresh V2 | Retained V2 | Rust | Time saved | Retained over Rust |
| --- | ---: | ---: | ---: | ---: | ---: |
| Short | 2,649 / 2,832 | 2,464 / 2,615 | 2,394 / 2,526 | 7.0 / 7.7% | 3.0 / 3.5% |
| Full, empty | 3,033 / 2,958 | 2,795 / 2,780 | 2,718 / 2,690 | 7.9 / 6.0% | 2.8 / 3.3% |
| Full, 4 bytes | 3,519 / 3,149 | 3,291 / 2,928 | 3,203 / 2,826 | 6.5 / 7.0% | 2.7 / 3.6% |
| Full, 1,024 bytes | 3,346 / 3,123 | 3,091 / 2,874 | 3,023 / 2,798 | 7.6 / 8.0% | 2.2 / 2.7% |
| Full, 65,535 bytes | 7,188 / 6,813 | 6,672 / 6,609 | 6,359 / 6,234 | 7.2 / 3.0% | 4.9 / 6.0% |

Retaining one vector per file reduced 24,576 allocation or resize
calls for 4,096 updates to six. Requested bytes fell from 1,032,192
to 252. Peak storage remained 128 bytes. Rust used no heap storage.
The explicit copy and move counters remained zero. Every write and
borrowed byte count agreed. On the largest payloads the difference
between rounds was larger than the median gap to Rust.

In the assembly from the command above, follow
`vn2_call_log_bytes__append_word` to its helper. There are four
sites that may call `vn2_vec_grown` per word. The 80-byte record
writer calls that helper for 20 words. The counted run shows that
after the first record the growth calls are no longer taken. The
checks remain. A next experiment is to overwrite an existing
fixed-size short header by index. Keep the guard and compare the
resulting bytes, counters and timings on the same workload.
