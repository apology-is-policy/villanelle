# Native adjacent merge of owning rows

The compiler specializes the private merge reached from an import of the public ordering module. The C driver calls the generated wrapper for that concrete instance. Each row has a u32 key and a separately allocated string identity. The Rust control moves an identically laid out owning row with a drop guard and the same tie rules. Both compare the left row to the right row, buffer the shorter run, and reserve half the full vector, including untouched sentinels. Both implementations leave every original allocation in its expected sorted position.

From this directory on x86-64 Linux, with rustc and clang on PATH, run the following command after building the release v2 compiler.

```sh
bash measure.sh ../../../v2/target/release/vn2
```

The cursor version uses production compiler 736a20a. To reproduce the earlier version with the same driver, use the same checkout and substitute v2/src/codegen/guarded_merge.rs from d290a79 in a disposable worktree before rebuilding the compiler. Both sets of 128 cases ran sequentially on the same hosted Intel(R) Xeon(R) 6975P-C with rustc 1.97.1 and clang 18.1.3. Compilers used level 3 optimization and the native CPU target. The process was pinned to one available CPU. The workload covers 64 and 4,096 rows, four split points, interleaved, opposite-block, duplicate and irregular keys, ascending and descending order, and newly allocated or retained scratch.

The C driver prepares independent owners, a reference permutation and the scratch outside the timer. The cold cases include the single scratch allocation. Each batch exercises eight 4,096-row merges or 96 64-row merges. The two methods alternate first place across ten rounds. The first two rounds warm up. For each method, the reported time is the average of its first-position and second-position medians. A separate instrumented executable counts comparator calls, whole-row writes, allocation requests and bytes, and frees. It requires all five counts to match the equivalent Rust control on every case.

Across these 128 cases, the first implementation was within 1.2× of equivalent Rust on 2 cases, with median time ratio 1.864 and range 1.119–3.849. Its loop recomputed addresses from two remaining counts on every comparison. The cursor implementation was within 1.2× on 128 cases, median 0.927, range 0.599–1.161. Both had exactly the Rust operation and allocation counts throughout.

For 4,096 interleaved rows with 2,048 on each side and a retained buffer, ascending native took 18,239 ns and Rust 18,600 ns. Each executed 4,095 comparisons and 6,144 whole-row writes (196,608 logical bytes), with zero allocator requests or frees. The largest time ratio was 1.161 for 4096 rows, left length 512, irregular keys, descending=0 and retained buffer=1. The per-method raw batches, summaries, counters and disassemblies of each selected merge are in baseline/ and optimized/.

[Hosted paired measurement](https://github.com/apology-is-policy/villanelle/actions/runs/48755322720). The complete public sorter includes run preparation and scheduling, outside the timed region here.
