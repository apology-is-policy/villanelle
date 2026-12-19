# In what order should recovery open the files?

A job can have its full record in file 2 and a change of state in file 10.
Reading the update first can lose it. Neither the [directory
stream](https://man7.org/linux/man-pages/man3/readdir.3.html) nor
[Rust's directory iterator](https://doc.rust-lang.org/stable/std/fs/fn.read_dir.html)
promises numeric order.

[Upstream](https://github.com/beanstalkd/beanstalkd/blob/25085c5f/walg.c#L17-L50)
finds the endpoints and tries numbers between them. The alternatives here
are to push the file numbers into a vector and sort it once, or insert them
into an ordered map and visit the keys. All three take the same distinct
canonical numbers from a simulated scan. A spelling that only affects the
next writer number stays outside the input.

## What one recovery would cost up to the file headers

The table gives median milliseconds for one ordering and all the header
reads. The input is shuffled except for the single file. Files and directory
entries may already be in the system cache.

| Files | Step between numbers | Range | Vector | Map | Range attempts |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | 1 | 0.0105 | 0.0105 | 0.0105 | 1 |
| 8 | 1 | 0.083 | 0.085 | 0.084 | 8 |
| 64 | 1 | 0.688 | 0.676 | 0.679 | 64 |
| 64 | 2 | 0.722 | 0.670 | 0.670 | 127 |
| 64 | 128 | 6.324 | 0.676 | 0.684 | 8,065 |
| 1,024 | 1 | 10.929 | 11.572 | 11.178 | 1,024 |
| 1,024 | 8 | 17.039 | 11.454 | 11.530 | 8,185 |

I recommend sorting the numbers once. With gaps, both collections confine
the work to files actually seen. With consecutive numbers the range uses no
extra storage and won the larger trial. Only one pass needs the numbers.
At 1,024 files the vector made 12 allocations or resizes and requested
10,416 bytes in total, with 6,272 live at peak. The map made 31 requests
for 14,280 bytes in total, with 13,240 live at peak. Neither approach needs
an allocation per missing file. The author chose to collect and sort
the numbers once on 18 December 2026.

## Cost away from file I/O

The same host can look up a version byte in memory. At 4,096 shuffled,
consecutive numbers, in microseconds per operation, the range took 9.22
against Rust's 8.91, the vector 150.81 against 42.35 and the map 172.00
against 272.65. Rust's unstable sort took 35.08. All the keys are distinct.
The map uses a dummy byte in both languages. Rust uses
[`BTreeMap`](https://doc.rust-lang.org/stable/std/collections/struct.BTreeMap.html)
and the vector comparison uses
[`sort`](https://doc.rust-lang.org/stable/std/primitive.slice.html#method.sort).

The vector gap remains. In that case the Rails sort and collection made
14 requests totaling 41,136 bytes and peaked at 24,704, against Rust's
12 for 49,136 and a peak of 32,768. The generated LLVM contained explicit
copies of 171,608 bytes and moves of 126,416 bytes in the counted run.
The map moved 785,988 bytes. These counts precede optimization and exclude
scalar stores and allocator internals. Rust movement was not measured.
In the separately optimized assembly the vector calls the growth helper
and the sort. The sort retains four copy and four move call sites as well
as calls to helpers that move data. To isolate the gap next, measure the
same keys already in the vector and count comparisons and bytes by run
extension and merge. The disk readings alone do not measure sort speed.

## Reproduce

From the repository root with a built V2 compiler, run

```sh
d=experiments/collections_review/log_order
python3 -B "$d/probe.py" "$VN2"
python3 -B "$d/measure.py" "$VN2" "$RESULTS"
"$VN2" emit-llvm "$d/order.rails" > "$RESULTS/order.ll"
clang -Wno-override-module -O3 -S "$RESULTS/order.ll" -o "$RESULTS/order.s"
```

The measured target was 64-bit ARM, with Clang 21 at O3 and link-time
optimization for Rails, and rustc 1.97.1 at opt-level 3. Both link the
same separately compiled C header reader. Each file has 4,096 bytes.
Opening it, reading four bytes and closing it are timed. Preparing the
input, launching the program, creating files, opening the directory and
printing the answer are outside the timer. Listing and parsing names,
decoding the records and rebuilding the queue are outside this study.

For each shape, the driver checks the number of probes, the ordered digest
of numbers and versions and the accumulated digest. Every seventh file
starting at the first has version 5, the others version 7. A second build
counts allocations. Thirteen rounds shuffle the measurements with a fixed
seed. The median omits the first round. Both the [first
run](results/previous.csv) and [repeat](results/summary.csv) printed
`84 cases, 13 rounds. Every count and digest agreed.` The repeat supplies
the table. Columns ending in `_ns` give time per operation, `ratio` divides
the Rails time by Rust's, and sizes are in bytes. The probe printed
`Three files, two gaps. 21 changes caught.` It removes the middle file,
shortens a header and changes a version across the seven implementations.
