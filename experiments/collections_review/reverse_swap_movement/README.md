# Indexed exchange in a 31-row reverse run

Keep the public sorting source and current typed exchange. On the original EPYC 9V74, a whole-row memory copy sped up the isolated reversal in both link placements. The complete checked sort improved from 1.253× to 1.195× matched Rust in one placement and slowed from 1.272× to 1.322× in the other. The 1.2× per-workload target remains open.

## What the public path does

The checked public `ordering.sort` sees a single descending natural run when sorting these rows in ascending order. It compares 30 adjacent row pairs, swaps 15 distinct pairs, writes 30 row destinations and returns the original vector. No allocation, scratch row, pending-stack entry or insertion occurs. Rows have a `u32` rank followed by an owned string. On the 64-bit C ABI the owner fields are a pointer, length and capacity at offsets 8, 16 and 24. The 32-byte stride includes four bytes of padding after the rank. Rust uses the same representation with a real destructor and calls slice `reverse()`. The separately timed stage checks only the reversal. The full public path includes the real comparator, preparation, scheduler, resource completion and return. [Earlier stage and scheduler evidence](https://github.com/apology-is-policy/villanelle/blob/ec3d99f8708197bffd2824bb5d4e1d59e0b0f8c7/experiments/collections_review/powersort_native/reverse_run_study/README.md)

The ordinary LLVM swap evaluates its operands in source order, checks both bounds, handles equal indices as a successful no-op and transfers the values only for distinct in-range indices. On the 9V74 the exported reversal loop copies one side with a full-width 32-byte move and the other with 4-, 16- and 8-byte pieces. It also compares `lo` and `hi−1` on each iteration. The loop has already returned when unsigned `hi−lo < 2`. For machine-width modular arithmetic, `lo == hi−1` exactly when `hi−lo == 1`. Reusing the computed distance therefore allows LLVM to remove the redundant test here. It does not justify removing the public equal-index case. [Measured public input](https://github.com/apology-is-policy/villanelle/tree/4e4e7ee7a162b3a7d23f20280808e4464512b69b/experiments/collections_review/merge_rule_eligibility)

Four separately generated diagnostic modules change the emitted LLVM on this one instantiated owning-row program. The input module SHA-256 is `202ac422d4eea42b1015b057a6832645fa3b68e9660ca973cb49c340e2aa712d`.

| Diagnostic | Changed instructions |
| --- | --- |
| Distance | Use the equivalent predicate for distinctness in the reverse control. All movement remains typed. |
| Scoped | Pass only the two valid distinct slots to an always-inlined helper with separate noalias parameters. Keep the two typed loads and two typed stores. |
| Copied | In that helper copy the left element to a temporary, the right element to the left, and the temporary to the right using LLVM memcpy with the actual type stride. |
| Both | Combine the distance predicate with the scoped complete-object copy. |

The transfer diagnostics cover all four swap sites in the public program. They use pointer-preserving typed loads/stores or memcpy. The helper does not read padding as a scalar. Its scope is the movement of this non-zero-sized row only. It has no Rails frame, resource destructor, heap request, host callback or new outcome. The distance diagnostic depends on the same live `hi` and `lo` values on both sides of the comparison. A compiler transformation for arbitrary callers would have to establish that condition from their actual expressions. No general compiler implementation is proposed.

## Measured outcomes

These are medians in ns at the public entry and at the standalone reverse control on the original EPYC 9V74. Each entry is measured within each of two binaries with opposite object order. Rust std is a separate stable sorter. Its ordinary-sort ratios here were 0.908× and 0.937× (Villanelle time / std time).

| Implementation | Public A | Public B | Public / matched Rust A, B | Reversal A | Reversal B |
| --- | ---: | ---: | ---: | ---: | ---: |
| Ordinary | 45.38 | 44.71 | 1.253, 1.272 | 26.01 | 25.59 |
| Distance | 44.64 | 44.70 | 1.232, 1.272 | 26.37 | 25.88 |
| Scoped | 45.38 | 44.89 | 1.253, 1.277 | 26.00 | 25.70 |
| Copied | 43.29 | 46.47 | 1.195, 1.322 | 25.11 | 23.90 |
| Both | 43.89 | 47.08 | 1.212, 1.339 | 25.19 | 23.86 |
| Matched Rust | 36.23 | 35.15 | 1, 1 | 17.45 | 17.80 |

Scoped and ordinary produced byte-identical exported reversal bodies on all seven x86 workers. On Neoverse-N2 both were 116 bytes, with different machine instructions. The equivalent distance test shrank that function to 80 bytes on N2, from 127 to 110 on the two Intel hosts, and from 111 to 110 on the original 9V74. The last case demonstrates why instruction counts alone do not measure the remaining cost.

On the public 31-row sort, whole-row copying reached 1.094–1.107× matched Rust on Neoverse-N2 and 1.092–1.100× on Xeon 8573C. Xeon 6973P-C gave 1.099× in one placement and 1.204× in the other. On the 4,096-row random descending control it cost 4.9–6.0% against ordinary on the two Intel machines, while saving 1.6–1.9% on N2. Three further EPYC 7763 hosts and one EPYC 9V45 cover another eight placements. Machine symbols and raw times for all 16 placements are included. [Intel and ARM](https://github.com/apology-is-policy/villanelle/actions/runs/48856575977) · [Other AMD measurements](https://github.com/apology-is-policy/villanelle/actions/runs/48857219019) · [Original CPU](https://github.com/apology-is-policy/villanelle/actions/runs/48857400362)

## Correctness and method

A fresh CLI emitted the same ordinary public module. Four certificates from the separate dynamic checked exchange were validated. Across the two usize widths, -O0/-O2 and three exchange forms, the public C control handled 29,580 calls. These comprised 11,628 bounds misses, 1,632 valid equal-index no-ops and 16,320 distinct exchanges. A hook on the move block recorded zero moves for each miss or equal pair and exactly one exchange for each valid distinct pair. The C check examined every returned owner pointer and its bytes, rank, length and capacity. Each reversal variant also retained every owner on all 47,905 valid intervals for vector sizes 0–64. Inverting the generated distinct-index predicate in the 64-bit module made the C check abort on its expected move-count assertion. The original module passed the same command with -O2.

Separate instrumented full sorts covered reverse, random and duplicate-heavy rows. All four diagnostic modules matched the previous ordinary execution and equivalent Rust on all ten resource/work counters and every ordered pair of original owner IDs in each of five workloads. This includes 64,769 comparisons, 108,145 written rows, 2,048 scratch rows, peak pending depth 7, 127 pushes and pops, three allocation requests for 65,728 bytes, 65,664 peak live bytes and two frees on descending random 4,096. The existing native checks for fault release and frame refusal also ran on the ordinary compiler. This study did not repeat the earlier scheduler cancellation campaign on the diagnostic IR. [Fresh compiler and dynamic qualification](https://github.com/apology-is-policy/villanelle/actions/runs/48856855811)

The complete sort uses 40 timed rounds of eight functions after warm-up, including the original function at a second slot, matched Rust Powersort and Rust std. The reversal stage uses 36 timed rounds of six functions after warm-up. Every function appears equally often in each slot and after each other function within rounds. Each interval sorts 256 separately owned small arrays or four arrays of 4,096. Input construction, validation of ordered owner identities/bytes and destruction are outside the timed interval. The whole-sort controls include reverse 31/32, sorted 31 and random descending 4,096. Reversal-only controls include lengths 31, 32 and 63. Clang used -O3 -march=native, Rust 1.97.1 used -C opt-level=3 -C target-cpu=native -C panic=abort, and each binary ran pinned to a single logical CPU.

## Replay

From this directory, extract the raw data, check the per-file manifest and reproduce the time medians. The independent replays also checked predecessor and position counts, symbol addresses, counts of public outcomes and original-model medians.

```sh
sha256sum -c records.sha256
mkdir records
tar -xzf records.tar.gz -C records
(cd records && sha256sum -c MANIFEST.sha256)
python3 summarize.py records/timing/* > medians.csv
```

The check below rebuilds the two timed binaries and repeats the owning interval checks in an empty Linux directory. Use clang-15 on x86-64 or clang-18 on ARM, Rust 1.97.1 and GNU binutils. The companion comparator archive supplies the exact ordinary LLVM, C/Rust driver and headers. The source subdirectory in this archive contains the five measured LLVM modules, generated C and Rust, interval test and qualification workflow. Full CPU, version, symbol and disassembly records are archived for each host. An early processor-filter run stopped before measurement because `rg` was absent from all its runners. The subsequent runs use `grep`. [Initial processor dispatch](https://github.com/apology-is-policy/villanelle/actions/runs/48857031002)

```sh
study=$PWD
mkdir inputs replay
tar -xzf ../merge_rule_eligibility/records.tar.gz -C inputs
export RUSTUP_TOOLCHAIN=1.97.1 CLANG=clang-15
(cd replay && bash "$study/run.sh" "$study/inputs/qualification" "$study/inputs/source" "$study/records/source/original-ranges.c")
python3 summarize.py replay
```

The ordinary product in this evidence branch passed the repository’s strict gate with 773 Rust tests, 2,334 CLI runs across 369 files, 1,949 oracle/erased comparisons and 3,563 validated serialized certificates. The experimental LLVM modules were exercised by the separate native qualification and cross-processor timing jobs. [Strict gate](https://github.com/apology-is-policy/villanelle/actions/runs/48857728854)
