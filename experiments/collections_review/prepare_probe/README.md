# Preparing an owning Powersort run

The public vector swap underlies the private library control under test. Each query finds one natural run, reverses a strictly decreasing run, and stably extends a short run to at most 32 entries or the end of the source. It returns the exclusive end index. The model executes the same comparisons and adjacent swaps on 32-byte owning records. Each record contains a u32 key and a separately allocated string identity. The C driver supplies the same data layout to both compilers.

From this directory on x86_64 Linux with rustc and clang on PATH:

```sh
bash measure.sh /path/to/vn2 ../../../v2/library/ordering.rails
```

The measured library source is ce62c4a and the compiler is built from bcabcec. The hosted runner used rustc 1.100.1, LLVM 23.1.5, and clang 18.1.3. See environment.txt for CPU details. Both paths use level 3 optimization and native CPU features. Timing, performance counters and correctness checks are separate. All source construction, verification and destruction occur outside the timer. Methods alternate first place over one warmup and twelve per-method measured trials. The raw.csv file records the batch duration and size. trials.csv gives per-call median and two order statistics from the batches. The process is pinned to one available CPU.

The driver checks the original allocation address, key, and stability of every output row against a total order of key and original identity. Its independently determined run boundary comes from scanning the input keys and applying the minimum of 32. The two comparison directions, sorted, strictly reversed, duplicate and irregular inputs, starts zero and nonzero, and the empty suffix are included.

The separate traffic binary counts comparator invocations and the successful nontrivial exchange of two records. Rails counts the emitted swap move blocks. Rust counts the matching calls of its row exchanges. Logical row bytes written are 2 × exchanges × 32. These are row-level counts, independent of machine cache transactions. Link-time wrappers count allocation requests and frees around the call, and the emitted Rails module also rejects unexpected heap requests directly. The traffic.csv check requires identical comparisons and exchanges for both methods on all cases, with zero allocator traffic. The optimized compiler outputs are archived alongside the reports.

On the pinned Intel Xeon 6975P-C run, 32 of 36 median times were within 1.2× of the equivalent optimized Rust call. For a strict descending range of 4,087 rows beginning at index 9, Rails took 6,333 ns and Rust took 7,229 ns. Each made 4,086 comparisons and 2,043 swaps, writing 130,752 logical row bytes. For the ascending comparator on the 4,096-row duplicate-key input at index 9, 32 rows were prepared in 365 ns versus 293 ns. The remaining cases outside 1.2× were two empty suffix calls (2.320 versus 1.824 ns and 2.472 versus 2.003 ns) and the irregular 32-row input under ascending comparison (378.218 versus 313.898 ns). The earlier unpinned run reached 1.2× in 30 of 36 cases. These are individual run-preparation measurements.

All 36 traffic comparisons matched across implementations, with zero allocator requests or frees in either call. The archived optimized assembly shows residual range/equality checks in the Rails reverse and insertion loops and a dynamic comparator-direction branch inside insertion. The Rust insertion body has separate loops for its ordering directions. A follow-up measurement could isolate the remaining range checks by using the existing proof of distinct, in-bounds indices at these swap sites. No compiler lowering was changed in this checkpoint.

[Hosted pinned measurement](https://github.com/apology-is-policy/villanelle/actions/runs/48751188152) and [earlier hosted measurement](https://github.com/apology-is-policy/villanelle/actions/runs/48750763805).
