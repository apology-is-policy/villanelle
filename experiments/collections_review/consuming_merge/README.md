# The complete public consuming merge

At source `3140a35`, the ordinary `ordering.merge` call consumes two sorted owning vectors, appends the right vector to the left, creates empty scratch, merges the adjacent runs and returns the owning result. On three Linux x86-64 hosts the median Rails/Rust time ratio across the 128 cases with two nonempty runs ranged from 0.932 to 0.958. Empty-sided calls took longer relative to Rust.

| Host and source | Both runs nonempty, median (range) | Empty side, median (range) |
| --- | --- | --- |
| Xeon Platinum 8573C, baseline | 0.958 (0.622–1.087) | 1.454 (0.964–3.061) |
| Xeon 6975P-C, baseline | 0.932 (0.651–1.070) | 1.533 (1.007–2.854) |
| EPYC 9V74, baseline | 0.949 (0.727–1.172) | 1.479 (0.777–2.661) |
| EPYC 9V74, empty exit | 0.962 (0.722–1.184) | 1.195 (0.667–2.258) |

## Workload and measurement

The timed region begins at the public C wrapper for `combine` and ends when it returns the owning vector. The matched optimized Rust entry takes the same two independent allocations, uses `Vec::append` or transfers the whole right allocation into an empty left, and performs a stable adjacent merge with a fresh half-buffer and a guard that restores its remaining rows. Input creation, output checking and output disposal happen outside the timer. Releasing consumed input and scratch allocations happens inside.

Each row holds a 32-bit rank and owns a distinct eight-byte allocation. Every result is checked against an independent stable order by rank and original position. Checks include the pointer and contents of every returned owner, in both comparison directions. Test cases use 64 or 4,096 rows, six split positions, tight or pre-reserved left storage, and interleaved, opposite-block, tied and irregular runs. One case has two empty vectors. Among the 65 empty-sided controls some inputs differ only in a pattern or direction that a merge with an empty side never compares.

The two implementations run alternately first and second on the same assigned CPU. Each shape has two warm-up rounds and eight measured rounds. For each shape, the **order-balanced ratio** is the geometric mean of the median paired ratio with Rails first and the median with Rust first. Both order medians and the unstratified paired median are in each `medians.csv`. Allocator and cache state can materially change the two orders. On the EPYC baseline one 64-row shape gave 3.946 Rails-first and 0.241 Rust-first, yielding 0.975 order-balanced and 1.959 under the unstratified median. The measurement does not resolve small differences for that shape.

The separate counting build records comparator calls, row writes in the guarded merge, rows appended, and the number of live left rows relocated when `realloc` changes the backing pointer. Allocator-internal byte traffic was unmeasured. It also records allocations, reallocations, total bytes requested and frees within the call. The time build carries no instrumentation. Both languages use their own optimized code generators with `-O3` and native CPU tuning. Compiler versions are recorded for each run.

On the first Xeon, all 193 shapes agreed in every count above. For 4,096 tied rows split evenly with a tight left buffer, each implementation made 4,094 comparisons, wrote 6,142 rows in the merge, appended 2,048 rows, and relocated 2,048 live left owners. One allocation and one reallocation requested 196,608 bytes in total, and two buffers were freed inside the call. An empty right input with zero capacity needed no allocator call, comparison, or row write. A separate ownership check gives the empty input allocated spare storage on each side in turn and requires exactly one free, the original populated allocation, and zero comparisons and row writes.

## Empty-side control

The optimized baseline assembly still calls the adjacent merge and recovers the scratch header after joining the inputs on the empty path. The source control returns the already joined vector when either original run is empty. The owning append executes first, including disposal of any empty allocated input. The private control updates the exact reviewed module checksum for that single change. The full source match and all other specialization conditions still apply.

On the same EPYC host the left-empty median fell from 1.270 to 1.055 and the right-empty median from 2.257 to 1.767. The baseline and control ran separately on this host, each interleaving Rust with Rails. The control revalidated 1,873 certificates and passed all eight public merge, guarded native and provenance tests. The baseline revalidated 1,857 certificates. The owner checks also ran under AddressSanitizer in each case.

**Recommendation.** Keep the empty exit as a candidate for the standard library. The measured improvement is concentrated in trivial calls, and many right-empty cases remain slower than Rust. Measure a direct empty-input return with explicit disposal against the current post-append control if that path matters to callers.

## Reproduction

From the repository root on Linux with Rust, Clang, GNU binutils, Python 3 and `taskset` available, run

```sh
cargo build --manifest-path v2/Cargo.toml --release --locked --bin vn2
experiments/collections_review/consuming_merge/measure.sh v2/target/release/vn2 /tmp/consuming-merge-results
```

The script checks the actual Rails source, validates the certificates, confirms the guarded body in the emitted LLVM, and writes raw timings, counts, medians, sanitizer results and both optimized assembly files. For the empty-side comparison, apply `empty-control.patch` to a separate checkout with the library and compiler at `3140a35`, rebuild the compiler, and repeat the same command with a second results directory.

The raw CSV files under `results/` are gzip-compressed. Each set retains the elapsed time and batch size of every measured pair, the instrumented counts, sanitizer observations and compiler and host details. The first two baseline measurements ran independently. The third baseline and the empty exit shared a host. [Initial run](https://github.com/apology-is-policy/villanelle/actions/runs/48761676967) · [Independent repeat](https://github.com/apology-is-policy/villanelle/actions/runs/48762041607) · [Baseline and empty exit](https://github.com/apology-is-policy/villanelle/actions/runs/48762341494) · [Allocated empty inputs](https://github.com/apology-is-policy/villanelle/actions/runs/48762395920)

## Cost of the public call

A further run compared three entry points on one Xeon 6975P-C. It called
the importing Rails control, the closed public `ordering.merge` C wrapper,
and the same optimized Rust function. It held work and owners identical.
Six warm-ups visited all six execution orders. Each order then ran twice.
Each ratio below is a median across shapes of the geometric mean of the six
within-order median paired ratios, so the three columns need not divide exactly.

| Input | Cases | Import / Rust | Direct / Rust | Import / direct |
| --- | ---: | ---: | ---: | ---: |
| Both nonempty | 128 | 0.930 | 0.916 | 1.008 |
| Empty left, populated right | 32 | 1.171 | 0.846 | 1.431 |
| Populated left, empty right | 32 | 1.820 | 1.122 | 1.838 |

The extra public call accounts for much of the observed right-empty cost on
this host. Its effect on the median with two nonempty inputs is smaller. The
raw rows also include two empty vectors. Comparisons, join and merge row
writes, allocation/reallocation/free counts and requested bytes matched for
all three implementations on every shape; instrumented owner checks also ran
under AddressSanitizer. These timings concern the call boundaries in this
consumer. [Three-entry run](https://github.com/apology-is-policy/villanelle/actions/runs/48764255897)

To reproduce, use the library and compiler at `36acaa47`, copy this experiment
directory into that checkout, apply `public-entries.patch` at the repository
root, and run the same build and measurement commands above. The raw output
and per-shape ratios are under `results/public-entries/`. The compiled sort
and merge bodies were also compared independently with their measured source.
[LLVM comparison](https://github.com/apology-is-policy/villanelle/actions/runs/48763982409)
