# Checked indexed swap on owning rows

The public Rails control and the Rust reference cross the same C ABI. Each
32-byte row owns a separate heap string. Both implementations check both
indices, return the selected outcome and exchange valid, distinct owners
in place. The Rust row has a destructor and does not implement `Copy`.

From this directory on x86-64 Linux, run:

```sh
bash run.sh /path/to/vn2 /tmp/indexed-swap-results
```

The runner pins one logical CPU. Each trial applies 262,144 precomputed
index pairs. Eleven measured trials follow one warm-up, alternating
which implementation runs first. Inputs, the reference permutation and
string allocations are prepared before timing. Each trial checks a
position-weighted sum of outcomes, the entire final permutation, the
original pointer and content of every string, and the vector descriptor.
Allocator wrappers count calls, frees and requested bytes in the hot loop.

The random and adjacent workloads swap entries from the whole vector.
Mixed requests include one bounds miss and one equal valid pair in
each group of four. The self and miss workloads isolate the two paths
that leave all entries in place. The raw sample count is 330 across
three vector sizes, five workloads and two implementations. The
instrumented calls requested zero bytes, allocated nothing and freed
nothing in every sample.

On 4,096 rows the median adjacent exchange took 2.132 ns in Villanelle
and 1.672 ns in Rust, or 1.275 times the Rust time. Random exchanges
took 2.076 and 1.703 ns, or 1.218 times. The other thirteen cases were
within 1.2 times Rust on this run. At 65,536 rows random exchanges took
4.483 and 4.231 ns.

The emitted x86-64 code moved 64 bytes out of the two vector slots and
64 bytes back for a distinct, successful exchange. Villanelle used
16-byte loads and stores for the descriptor halves. Rust used 32-byte
moves and a temporary stack slot. The next comparison is an aggregate
exchange that lets the backend choose wider copies. The logical movement
count excludes cache transfers and the contents of the owned strings.
This benchmark measures the individual public call. The stable sort
has its own comparator, merge and allocation workload.

See `toolchain.txt`, `summary.csv` and `timings.csv`. The two builds used
`clang -O3 -march=native` and `rustc -C opt-level=3 -C target-cpu=native`.
