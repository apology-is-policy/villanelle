# Insertion movement in the public owning-row Powersort

The original 4,096-row misses were duplicate-heavy input sorted ascending and random input sorted descending. Both appeared on AMD EPYC 9V74 with Clang 15.0.7. Replaying the original four-vector batch with balanced method order had already brought both cases below 1.2× the original Rust Powersort. The largest remaining ratio on that host was 1.203924× the alternate Rust run scan. These experiments retain the original checked public sort, comparator, run length, merge schedule and workspace as controls. [Original measurements and balanced replay](https://github.com/apology-is-policy/villanelle/blob/ab5911988ae3cd9bc0e70a71b690e81b10d2e111/experiments/collections_review/powersort_native/comparator_rule/compiler/placement/README.md)

## Reduce writes during insertion

The library extends short runs to at least 32 elements. Each successful comparison during insertion swaps two adjacent owning rows. The experimental LLVM scans the same predecessors with the original comparator, stops at equality, then shifts the preceding block once and places the retained row in its destination. The matched Rust version makes the same scan and calls `rotate_right(1)`. The comparison covers the complete sort through its public C entry. The LLVM change applies only to the 32-byte owning-row specialization. An invocation outside the insertion control's source precondition delegates to its original body. [Candidate generation](generate.py)

| Work for one sort of 4,096 owners | Duplicates ascending | Random descending |
| --- | ---: | ---: |
| All comparisons | 60,217 | 64,769 |
| Insertion comparisons | 32,402 | 36,020 |
| Nonempty blocks | 3,336 | 3,479 |
| Predecessors shifted | 28,795 | 32,555 |
| Largest block in rows | 31 | 31 |
| Original whole-sort row writes | 99,561 | 108,145 |
| Block-move whole-sort row writes | 74,102 | 79,069 |
| Whole-sort destination bytes saved | 814,688 | 930,432 |
| Allocation requests / requested bytes | 3 / 65,728 | 3 / 65,728 |

Both languages produced byte-identical ordered comparison traces, with the original owner ID of both operands recorded on every call. Across 132 counted workloads per host, each candidate retained the comparator count, scratch size, stack depth and pushes/pops, allocation count, requested bytes, peak live bytes and frees. Both languages agreed on whole-row writes. An independently computed stable order checked each row's rank and its string pointer, length, capacity and bytes. A mutation that treats equality as a reason to shift failed the owner-identity assertion on the duplicate case. [Counter and trace verification](verify.py) · [Insertion measurements](phase.py)

The following ranges use both fixed code positions, fresh and pooled storage, and both assignments of the original AMD CPU. The Intel host had one assignment. A ratio below one means the block candidate finished sooner.

| CPU and workload | Block / original Villanelle | Block / original Rust | Block / matched block Rust |
| --- | ---: | ---: | ---: |
| EPYC 9V74, duplicates | 0.826–0.898 | 0.877–0.921 | 1.268–1.345 |
| EPYC 9V74, random | 0.844–0.892 | 1.018–1.065 | 1.237–1.381 |
| EPYC 9V74, mixed runs | 0.995–1.058 | 1.104–1.185 | 1.192–1.264 |
| Xeon 6975P-C, duplicates | 0.875–0.891 | 0.885–0.929 | 1.110–1.121 |
| Xeon 6975P-C, random | 0.887–0.910 | 0.916–0.946 | 1.063–1.066 |
| Xeon 6975P-C, mixed runs | 0.961–0.975 | 0.970–0.993 | 1.002–1.040 |

Rust's standard stable sort was faster on both 4,096-row workloads and slower on the 32,768 mixed-run control. The candidate's speedup over the original implementation does not establish parity with Rust running the same movement. [Per-cell medians including standard Rust](movement.csv) · [Three-host movement run](https://github.com/apology-is-policy/villanelle/actions/runs/48829117631)

## Separate code size from comparator work

On EPYC 9V74, the original object had 7,341 executable bytes. The block candidate grew to 12,501. Most growth was in the public sort's internal body (2,448 bytes) and its repair wrapper (2,240 bytes). Preventing the compiler from inlining the private insertion routine reduced the object to 4,995 bytes. Random descending took 1.029–1.043× the inlined version on this host. Outlining cut the mixed-run time to 0.931–0.944×. Across the other two hosts the random case ranged from 0.997× to 1.012×. [Outlining medians](outline.csv) · [Disassemblies and compiler output](https://github.com/apology-is-policy/villanelle/actions/runs/48830064472)

Optimized Rust dispatched on direction before scanning the predecessors and used separate unsigned branches for the ascending and descending scans. The generated concrete comparator still tested direction in the scanning path. A second probe calls the original comparator on the first pair. Only a strictly preceding row can start the scan, so the first comparison has already read the concrete rule's immutable Boolean before the probe selects a loop. The original comparator then receives an equivalent immutable Boolean in each chosen loop. Instrumentation compared the entire sequence of operand owners. This specialization requires the exact closed single-Boolean comparator used by the fixture. [Direction probe](direction.py)

On two EPYC 9V74 assignments, selection reduced the duplicate time to 0.863–0.910×, random to 0.877–0.897× and mixed runs to 0.931–0.957× the plain block mover. Against matched block Rust, duplicates reached 1.116–1.175×, random 1.189–1.208× and mixed runs 1.136–1.177×. The 1.208× random maximum repeated on both assignments. On EPYC 7763 with Clang 18 all twelve cells were at most 1.082× matched block Rust. [Direction medians](direction.csv) · [Three-host direction run](https://github.com/apology-is-policy/villanelle/actions/runs/48830802042)

## Inline a single-row shift

Rust emits inline row transfers for a shift of exactly one predecessor, and calls the memory mover for longer blocks. Exactly 325 of 3,336 duplicate-case blocks and 318 of 3,479 random-case blocks move one predecessor. Applying only this special case after direction selection yielded the following ranges against that same direction-selected mover. [Single-row control](single.py) · [Per-cell medians](single.csv) · [Three-host run](https://github.com/apology-is-policy/villanelle/actions/runs/48831309388)

| CPU | Duplicates | Random | Mixed runs |
| --- | ---: | ---: | ---: |
| EPYC 7763, Clang 15 | 0.994–1.004 | 0.994–1.019 | 0.995–1.002 |
| EPYC 9V74, Clang 15 | 0.953–1.024 | 0.976–1.037 | 1.009–1.030 |
| Xeon 6975P-C, Clang 18 | 0.993–1.009 | 0.996–1.002 | 0.994–1.007 |

On the 9V74 the single-row implementation reached 1.093–1.144× matched Rust on random input and 1.149–1.210× on duplicate input. The corresponding ratios across the other hosts were at most 1.134×. On the 9V74, effects changed sign between the two layouts or allocation disciplines. A mutation that reverses the selected descending rule, and another that loses the sole predecessor during a single-row shift, each failed the exact-owner assertion on 4,096 random descending rows.

## Recommendation for the author

**Keep the current production Powersort and its half-vector merge workspace.** Carry the comparison-first block movement and demand-preserving direction selection into a full-matrix experiment. Together they reduced writes and improved both previously troublesome workloads on repeated assignments of the original host. The private single-row shortcut and the outlining change did not give a consistent speedup on those workloads. On duplicate-heavy rows Rust's standard stable sort remains substantially faster, so these changes do not settle an equal-key algorithm choice.

The next decision needs the full 108 timing workloads on x86 and Arm, with configurable comparators beyond the single-Boolean fixture. The row-specialized movement must also preserve the language's full ownership, bounds and completion obligations before it could become a generic compiler or library implementation. Across the four studies, 119,664 timed trials covered 358,992 full, owner-checked sorts. They answer the two residual cases and the mixed-run control. The whole-sort performance exit remains open.

## Reproduction

The measurement pins the LLVM produced from the original public Rails source by SHA-256, links native CPU optimized objects with Rust 1.97.1, and measures four-vector batches at 4,096 and one vector at 32,768. Each layout uses the same cyclic order. Each predecessor/method pair occupies each ring position once per repeat, with three repeats. Every balanced cell therefore has 108 samples per method. Input generation, rotation back to input order, owner validation and destruction run outside the timer. The raw archives include both layouts, all timed trials, schedules, compiler receipts and allocation counters where collected. [Movement manifest](results/movement-manifest.csv) · [Outline manifest](results/outline-manifest.csv) · [Direction manifest](results/direction-manifest.csv) · [Single-row manifest](results/single-manifest.csv)

Run the following commands from this directory. The first command checks the archived timings by hash and recomputes each median from the balanced trials. The other commands build the experiment from the pinned LLVM artifact on a compatible Linux runner.

```bash
for stage in movement outline direction single; do python3 archive.py "$stage" | diff -u "$stage.csv" -; done
study=$PWD
gh run download 48782893208 --repo apology-is-policy/villanelle --name loop-emitted --dir input
(cd input && bash "$study/measure.sh" a b)
(cd input && bash "$study/outlined.sh" a b)
(cd input && bash "$study/measure.sh" --direction a b)
(cd input && bash "$study/measure.sh" --single a b)
```

The first attempt at a crossed layout failed before timing when the preparation routine moved inside its object's text section. Both variants now put preparation in its own fixed slot. Each run checks that the public entry and hot preparation addresses exchange positions while the control functions stay fixed. [Failed layout check](https://github.com/apology-is-policy/villanelle/actions/runs/48828520374)
