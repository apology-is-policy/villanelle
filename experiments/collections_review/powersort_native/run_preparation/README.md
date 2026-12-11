# Public Powersort run preparation

The public sort uses one comparison to choose a natural run’s direction. In the source studied here, a strict descending scan ends on equality or ascent. An ascending scan ends only on descent. The bounded extension computes its exclusive endpoint once. When the remaining length exceeds 32, the first index plus 32 fits in `usize`. A long natural run may already end beyond that endpoint.

The caller imports the standard ordering module, supplies an owning 32-byte row and uses the original dynamic comparator. The source change leaves the comparator and the guarded merge intact. It introduces no LLVM alias or purity promises. The original source SHA-256 is `8544ac6adbc1d250c2be7bf6fe1d98ae8149235b29dc2e56a2ef68d0a17be3ad`. The two run-preparation changes give source SHA-256 `229748fabf0b39d852f54118e6b6c428dd75ed22dbf65fd2f680b34f9dc5ff6f` on top of the explicit swap result in `123b5946`. The replay of the unmodified public caller gives LLVM hashes `47f594a15e0cbd35860622079f8100a88e3cbb4d9f1ffebba85bc6e29fb0b530` and `4c318e7cd7bfe44625cc3e9f38c5c2f31ac4fae22c8426f798b597bdb5e58cf2`, respectively.

## Source and compiler comparisons

The unit of comparison is the median time per sort across eleven retained batches. The 108 combinations use both comparator directions, six shapes and nine lengths from 31 through 32,768. Allocation and ownership observations additionally include lengths zero and one. Each timed implementation receives its own allocation and strings. The driver validates every output row against its original identity outside the timer. The previous benchmark describes the generation, allocation accounting, process pinning and rotation.

| Source control | AMD EPYC 9V45 within 1.2× original Rust | Intel Xeon 6975P-C within 1.2× original Rust |
|---|---:|---:|
| Original | 53 / 108 | 53 / 108 |
| Separate scans | 76 / 108 | 71 / 108 |
| Separate scans and fixed minrun limit | 86 / 108 | 76 / 108 |
| Separate scans, fixed limit and first-run return | 99 / 108 | 71 / 108 |

With the explicit swap result in the compiler, three EPYC 9V45 runs compared the separate scans and fixed limit to a Rust implementation with the same scan branches. The number of cases within 1.2× was 105, 82 and 93, with geometric mean ratios of 0.987, 1.046 and 1.014. In those same processes the selected source reached 80, 78 and 85 cells against the original Rust implementation, and the original Rails source reached 37, 39 and 36. Giving both implementations an explicit first-run return improved the Rust comparator substantially in these samples. The corresponding Rails candidate reached 94, 81 and 75 against that Rust implementation. [Original compiler source controls](https://github.com/apology-is-policy/villanelle/actions/runs/48760528922) · [Both emitters and the separate Rust controls](https://github.com/apology-is-policy/villanelle/actions/runs/48761220506)

An independent qualification compiled the selected module as the sole standard library. All three native jobs independently checked 2,320 certificates, object identity, stable output, all 132 comparison and movement cases, requested and peak bytes, allocation/free balance, stack occupancy and sanitizer controls. Against Rust with matching source branches, AMD EPYC 9V74 with Clang 15 reached 22/108 (1.320× geometric mean, 2.338× worst), Intel Xeon Platinum 8573C with Clang 18 reached 81/108 (1.079×, 1.355×), and ARM Neoverse N2 with Clang 18 reached 82/108 (1.120×, 1.314×). The corresponding numbers against the original Rust were 43, 108 and 94. Rust standard stable sort was as much as 5.231× faster on duplicate-heavy input. [Complete checked native run](https://github.com/apology-is-policy/villanelle/actions/runs/48762883076)

The stateful C host computes each answer from the ranks and the ordinal of the comparison. A second implementation supplies the expected left and right owner identities for every call and the exact final row order. The test covers lengths 0, 1, 2, 3, 7, 31, 32, 33, 63, 64 and 65, in both directions. It runs with 32-bit and 64-bit `usize` at `-O0` and `-O3`. Mutating the descending scan to continue on equality made the test abort on `seen == count` with the 5,4,4 plateau. Earlier sparse stimuli let this mutant survive. The execution record retains both stages. [Qualification and mutant](https://github.com/apology-is-policy/villanelle/actions/runs/48762883076) · [Earlier surviving mutant](https://github.com/apology-is-policy/villanelle/actions/runs/48762121449)

## Link order and LLVM version

The same two serialized LLVM modules were compiled and linked in two object orders. The entries below compare the selected source directly to the previous source, each in the same process, using the geometric mean across all 108 workload medians. A ratio above one is slower.

| CPU and Clang | Selected object first | Previous object first |
|---|---:|---:|
| AMD EPYC 9V74, Clang 15.0.7 | 1.098× | 1.101× |
| AMD EPYC 7763, Clang 18.1.3 | 0.947× | 0.940× |
| ARM Neoverse V3, Clang 18.1.3 | 0.999× | 0.963× |

The 9V74 result reproduced in both layouts, and the selected module won only 22 of 108 cells in each. Wall times against Rust varied appreciably in the shared runner pool, especially in the first EPYC 7763 executable. Retain the per-process data when interpreting an individual ratio. Every entry ran the same row identity assertions. [Layout-controlled public sort](https://github.com/apology-is-policy/villanelle/actions/runs/48762717110)

The next run compiled the identical checked modules with Clang 15 and 18 on one Xeon 6975P-C. Selected/previous was 1.057× and 0.963× in the two links on Clang 15, and 0.954× and 1.004× on Clang 18. On another host with Clang 15, EPYC 7763, the same source reached 1.000× and 0.991×. Xeon 8573C with Clang 21 reached 0.886× and 0.843×; ARM Neoverse N2 reached 0.981× and 0.984×. Separating the scans alone, carrying the previous shared item in a loop parameter, and dispatching directly on each comparison's result all had counterexamples. The effect depends on CPU and placement as well as LLVM release. [Nine source forms on identical IR and paired compiler versions](https://github.com/apology-is-policy/villanelle/actions/runs/48765308040)

Callgrind counted only the public call, with all languages compiled for x86-64-v3. The 32-row random descending case took 8,216 instructions in selected Rails, 8,331 in previous Rails and 4,997 in the branch-matched Rust. For 4,096 sorted ascending rows those counts were 49,263, 49,266 and 45,167. Duplicate-heavy ascending at the same length took 1,495,291, 1,511,598 and 1,088,576. The hot preparation and merge operations still account for substantial work on disordered input. The six cases and Rust standard controls are in `instructions.csv`. [Counter and attribution files](https://github.com/apology-is-policy/villanelle/actions/runs/48762717110)

A separate experiment tested reasoned LLVM parameter attributes on the single Boolean ordering rule. Adding dereferenceability alone brought 33 and 46 cells inside the target on two AMD hosts, compared with 39 and 50 for normal emission. Annotating internal control parameters with readonly, noalias and dereferenceability reached 77 and 80. LLVM may exploit `noalias` around memory that any pointer modifies during a call. A C wrapper can forward its caller’s result buffer into the same activation, and a map can update its internal lookup finger during a shared operation. Aliasing two shared read-only values is separately legitimate. The measurements do not establish an alias contract for arbitrary borrowed records, empty values, host callbacks or returned origins. The selected source keeps the existing ABI. [Borrow attribute experiment](https://github.com/apology-is-policy/villanelle/actions/runs/48759113767) · [LLVM parameter attributes](https://llvm.org/docs/LangRef.html#parameter-attributes)

A four-site diagnostic for already-proved impossible swap misses preserved the evaluated bounds, arguments and destination and threaded the miss directly to the existing unreachable block. It changed only the archived public IR. On an AMD 9V45 with Clang 18, the selected source's paired native ratios were 0.942× and 0.960×. ARM N2 reached 0.966× and 0.960×. On AMD 9V74 with Clang 21 they were 1.001× and 1.009×. The ordinary standalone emitter accepts resolved inputs without running the checker, so a separate production implementation needs to account for proof origin and compilation cost. [Proved-site diagnostic, both link orders](https://github.com/apology-is-policy/villanelle/actions/runs/48765155553)

## Reproduction

Run `python3 summarize.py > reproduced.csv` in this directory and compare it with `summary.csv`. The script verifies the SHA-256 of every uncompressed data stream before recomputing the per-shape median, geometric mean, maximum and count within the target. `series.csv` gives the workflow run, runner, CPU, Clang and raw file for each series. `qualification.csv` records the certificate count and primary emitted LLVM digest. The archive retains all successful native timing jobs from the intermediate qualification attempts. One Ubuntu 22.04 attempt used Clang 14, which refused the LLVM opaque-pointer syntax before timing. A later attempt selected Clang 15.

The following refs contain the exact commands, Rust controls, IR, checkout and artifact assignments that produced the tables. Each workflow runs only on explicit dispatch.

| Comparison | Frozen workflow source | Command in the benchmark directory |
|---|---|---|
| Borrow parameters | `3b901a97fba18248f55b7e0f57c4bbbd2d3c8d69` | `bash borrow_controls.sh ../../../v2/target/release/vn2` |
| Seven source variants | `7bb1f3e68c78c6a885e082f0d93bfa3412ca52fe` | `bash natural_controls.sh ../../../v2/target/release/vn2` |
| Two swap emitters | `801022337853c67c84dbeec2fce2ab4f2b09cd8e` | `bash natural_controls_compare.sh CURRENT_VN2 PREVIOUS_VN2` |
| Single pinned source, C host and mutation | `d88f65019b050161367b20424fc19c2f23558a06` | `bash measure.sh ../../../v2/target/release/vn2` and the workflow’s four-way Rust comparison |
| Matched modules, two link orders and instruction counts | `a21859a8217b5991710c3e5c92d384811d41b1e8` | `PROFILE=1 bash natural_controls_layout.sh` on x86-64 |

For the source-variant studies, the workflow generates an isolated compiler whose standard module table names the exact full bytes and checksum of each experimental alternative. The independent single-source qualification uses the ordinary one-module guard. Both preserve the live typed comparator and helper checks. The source-only checkpoint is `42b2e33081ea8c8944a91e78ea3ccca94d6d4f2b`. Its complete short gate passed. A separate integrated source with the consuming-merge wrapper emitted byte-identical sort IR. The original scan remains the default. The separate scans improved several runs, but the result reversed on supported CPU and compiler combinations. The wall-clock threshold remains open across the full workload and compiler range. [Short gate](https://github.com/apology-is-policy/villanelle/actions/runs/48762914034) · [Integrated IR comparison](https://github.com/apology-is-policy/villanelle/actions/runs/48763982409)
