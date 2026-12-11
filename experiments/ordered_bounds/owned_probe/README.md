# Generic ordered search on records with an owned identity

The C driver calls the three public searches through a Rails instantiation of `ordering.comparator` on a 32-byte row. Each source row has a rank and a separately allocated identity string. Rust borrows the exact same C rows, whose identity type has a destructor and does not implement `Copy`. The two implementations use the same search progression, with Rust's `slice::partition_point` taking a rank comparison. The compiler is the hosted release `vn2` at e35bebf. The measured library revision is 30df5a5.

From this directory on x86_64 Linux with Rust, Clang, Python, GNU ld and util-linux installed:

```sh
bash run.sh /absolute/path/to/vn2
```

All input construction, query generation, row-identity checks, string destruction and output happen outside the hot loop. The two implementations share the slice, 65,536 precomputed needles, loop and C ABI. A hidden function pointer provides each call. Every third row starts a new even rank; odd ranks are misses. On a hit, the out-pointer must equal the first equivalent source row's address and identify its original owned string. On a miss, the returned insertion index must match the independent rank formula. This check runs for every input before timing. Each timed trial checks a sum of all returned indices and borrowed-row offsets.

The runs use 128, 4,096 and 65,536 source rows. Each query group includes pseudorandom needles and a repeated hit at the middle. One warm-up is excluded. Each of eleven measured trials processes the same 65,536 needles, and the two implementations alternate execution order. The process is pinned to one logical CPU. `timings.csv` contains raw elapsed nanoseconds per trial, and `summary.csv` gives the median nanoseconds per query. `allocations.csv` comes from a second binary whose GNU ld wrappers count allocator calls and requested bytes only during the hot loop. `environment.txt` records the hosted processor and toolchains. These measurements cover this concrete rank comparator and row size. The existing `../results/v2` benchmark measures direct queries on u32.
