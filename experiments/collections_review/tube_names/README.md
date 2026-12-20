# Finding a tube by name

[Upstream](https://github.com/beanstalkd/beanstalkd/blob/25085c5f/tube.c#L69-L100)
looks through its list for the first matching name. When a tube goes
away [the last takes its place](https://github.com/beanstalkd/beanstalkd/blob/25085c5f/ms.c#L47-L59).
The order of the surviving names is visible in `list-tubes`. Sorting
that list for lookup would change the protocol.

## The author's choice on 18 December 2026

Keep the slots in listing order. Scan while the list is small. At
160 live tubes build an ordered index from name to slot. Check
the first name in listing order before looking in the index.
Keep the index until the list empties to avoid repeated builds
near the transition. This experiment measures the component
operations, with no transition,
deletion, socket traffic or application timings.

Scanning has the lowest extra storage. Indexing earlier helps with
long names. The index adds a second copy of each live name and needs
an update on each creation and removal. At 160 short names building
and dropping it took 16.8 µs, a substantial cost when few lookups
follow. Measure churn with complete tube records before treating the
choice as a performance result for the server.

## Work

`scan` walks the active slots. `tree` uses the ordinary V2 ordered map.
`front` checks the first active name and falls back to the same map.
Names are owned and each query has independent storage. Slot `17i mod n`
is at position `i` and every chosen size is coprime to 17. Each of the
three lookups folds 2,048 results into a wrapping digest. Each hit adds
the slot plus one and each miss adds zero after multiplying by 257.

In `mixed` the names have 6 to 10 bytes and each draw has a one in four
chance of missing. In `hot` 15 of every 16 queries ask for the first
name and the rest use the same draws as `mixed`. In `wide` the same
numbers have a shared prefix and fill the 200 bytes the protocol allows.
`build` separately inserts the active names in order into a fresh index,
checks that every insertion is new, returns its size and frees the map.
Rust uses the same slot order, a vector of strings and `BTreeMap`.

## Results on 18 December 2026

Each lookup column gives the median time in microseconds per 2,048
queries. Peak bytes count the extra space for building the V2 index.
The measurements cover 130 cases including the separate builds.

| Names | Work | Scan | Tree | First then tree | Peak bytes |
| ---: | --- | ---: | ---: | ---: | ---: |
| 16 | mixed | 43.8 | 56.4 | 52.6 | 654 |
| 64 | mixed | 111.3 | 80.5 | 79.7 | 2,622 |
| 65 | mixed | 110.9 | 155.8 | 155.7 | 6,777 |
| 128 | mixed | 187.0 | 255.7 | 253.7 | 6,845 |
| 160 | mixed | 226.8 | 191.9 | 189.5 | 11,251 |
| 256 | mixed | 347.7 | 240.1 | 243.8 | 14,172 |
| 1,024 | mixed | 1,324.5 | 253.0 | 258.3 | 60,162 |
| 1,024 | hot | 92.8 | 34.0 | 22.8 | 60,162 |
| 1,024 | wide | 10,161.1 | 568.9 | 585.9 | 265,689 |

The generated module switches from a flat map at 64 entries to a
counted tree with linear searches of separators and leaves. For the
mixed queries the tree operation makes 11,002 string comparisons at
64 and 39,041 at 65. At 1,024 it makes 73,110. Checking the first name
before the tree here takes 258.3 µs against Rust's 136.1 µs. The
largest ratio was 3.17 for the plain index on eight hot names. The
scan and the first-name check both avoid that cost. The next comparison
should include the names and query frequencies of a running queue.
The [earlier map study](../README.md) also measured update costs.

Neither language allocated during lookup. Constructing the 1,024
short-name index took 1,078 allocations requesting 64,178 bytes in V2,
against 1,163 requesting 61,070 in Rust. V2 copied 8,371 bytes with
`memcpy` and shifted 732,784 with `memmove` in the build. The separate
[movement run](results/movement.csv) counts explicit calls and the sizes
given to them, excluding scalar stores and allocator moves. A comparison
can stop before it reads the whole length passed to `memcmp`.

## Reproduce

From the repository root with the path to the V2 executable in `vn`

```sh
study=experiments/collections_review/tube_names
python3 -B "$study/probe.py" "$vn"
python3 -B "$study/measure.py" "$vn" /tmp/tube-names
python3 -B "$study/movement.py" "$vn" /tmp/tube-names
```

The probe gave 105 runs in agreement between the two interpreters.
The nine directives include duplicate names, an inactive slot, bad
indices and case distinctions. The other 96 use a dictionary to check
permuted active subsets, including sizes on both sides of 64. Each of
13 deliberate changes failed a directive. The kernel checked with 187
certificates. Both native drivers check every aggregate against the
Python model through the measurement harness.

[Current](results/summary.csv) and [previous](results/previous.csv)
compiler runs produced identical LLVM, allocation counts and movement.
Their timings differ. Apple M2, clang 21 with `-O3 -flto` and rustc
1.97.1 with `-C opt-level=3`. Both ran under variable load. Each run
shuffled the cases and languages in 13 rounds and discarded the first.
Each sample times eight operations, multiplied for builds by the larger
of one and `floor(512 / n)`. Input generation, process launch, printing
and allocation probes run outside the timers. The underlying trial
times and tool versions are written to the result directory.

## Tube records

The [follow-up study](records.md) keeps the lookup rule above and
compares three ways to store a name and a tube's scheduling state.
It includes replacements, index construction and the storage still
held after most tubes disappear.
