# A typed comparator in the public stable sort

Retain the ordinary merge lowering. Reading a private copy of the ordering flag reduced the median for 4,096 random descending rows by 6.7–11.5% across six placements on three EPYC 9V74 runners. It increased the median by 2.1–6.3% on the EPYC 9V45. The split-loop alternative also had mixed results on the 9V45. Both alternatives increase the generated merge body. This study measures two x86-64 CPU models with LLVM 15.0.7 and Rust 1.97.1.

## Complete owning sort

The checked importing consumer calls public `ordering.sort` with a runtime choice of direction. All sorters receive the same 32-byte rows with individually allocated strings and a stable identity. The matched Rust Powersort uses the same natural runs, adjacent swaps for minimum-run extension, scheduling and directional half-buffer merge. Rust standard library stable sort is measured separately. Each elapsed interval includes the public entry, all sorting and the return of the owning vector. Input allocation, expected-order calculation, stable-rank checks, vector pointer/capacity checks, string pointer/byte checks and release occur off the timer.

For each of three workloads, six entries ran in 36 timed rounds and one separately labelled warmup. Each entry occupied each slot six times and followed each other entry six times within rounds. Each interval sorted four independent arrays of 4,096 rows or 256 arrays of 31 rows. The sixth entry calls the same ordinary function at the same address. Each worker linked two binaries with opposite object order. The table gives ranges of within-layout median ratios. Each ratio uses matched measurements on the same worker and layout. Lower is faster.

| 4,096 random descending | Worker/layouts | µs per complete sort | / ordinary | / matched Rust | / Rust std |
| --- | ---: | ---: | ---: | ---: | ---: |
| Ordinary | 9V74 / 6 | 243.43–248.03 | 1 | 1.169–1.193 | 2.460–2.528 |
| Local copy | 9V74 / 6 | 218.30–228.12 | 0.885–0.933 | 1.054–1.100 | 2.226–2.306 |
| Split loops | 9V74 / 6 | 223.23–226.20 | 0.905–0.927 | 1.076–1.090 | 2.273–2.290 |
| Ordinary | 9V45 / 2 | 193.14–199.17 | 1 | 0.966–0.992 | 2.683–2.785 |
| Local copy | 9V45 / 2 | 203.34–205.29 | 1.021–1.063 | 1.013–1.026 | 2.843–2.852 |
| Split loops | 9V45 / 2 | 198.92–199.32 | 0.999–1.032 | 0.991–0.997 | 2.769–2.782 |

Ascending random input on the 9V74 showed ratios of 0.914–0.944 for copy and 0.916–0.943 for split against ordinary. On the 9V45 the ranges were 0.969–1.000 and 0.995–1.003. The 31-row reverse control never enters the merge. Ordinary took 1.223–1.259× matched Rust on the 9V74 and 1.083–1.090× on the 9V45. On the 9V45 the split binary took 1.062–1.070× ordinary even on this control, demonstrating sensitivity to layout outside the changed path. The guarded merge's machine body was 710 bytes ordinary, 842 bytes with copy and 853 bytes with split on both models. Per-placement symbol sizes, addresses, assembly, median nanoseconds and raw trials are in the archive.

## Work and ownership

Separate instrumented binaries recorded the ordered pair of original owner IDs for every comparison, every row written, peak scratch and pending-stack use, and allocator traffic. Ordinary, copy, split and matched Rust produced identical byte streams and all ten counters in each row. Comparisons and allocator counts are available for Rust std. Its internal writes, scratch and scheduling are uninstrumented.

| Owning input | Comparisons | Row writes | Scratch rows | Peak stack | Push / pop | Requests / frees | Requested / peak live bytes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 4,096 random descending | 64,769 | 108,145 | 2,048 | 7 | 127 / 127 | 3 / 2 | 65,728 / 65,664 |
| 4,096 random ascending | 62,900 | 104,357 | 2,048 | 7 | 127 / 127 | 3 / 2 | 65,728 / 65,664 |
| 257 duplicate-heavy descending | 2,813 | 4,772 | 128 | 4 | 8 / 8 | 2 / 2 | 4,160 / 4,160 |
| 257 duplicate-heavy ascending | 2,814 | 4,787 | 128 | 4 | 8 / 8 | 2 / 2 | 4,160 / 4,160 |
| 31 reverse ascending | 30 | 30 | 0 | 0 | 0 / 0 | 0 / 0 | 0 / 0 |

Requests include growth through realloc. All intermediate live bytes return to zero. On 4,096 descending rows Rust std made 53,113 comparisons and requested 131,072 bytes once. The counted executions are separate from all hot timings.

## Which comparators qualify

The private compiler first resolves the sealed, instantiated merge and its concrete comparator. It reads the live types and body. The receiver must be a shared ordinary record with one boolean field. Both rows must share the same ordinary record type. The single body may test the receiver field, compare the same direct integer field of the two row parameters and exit with empty payloads. It must do both kinds of read. The concrete projections must agree with the live record fields and parameter types. This keeps pointer observation, reference escape, helper/host calls, mutation and map operations on their existing paths. A named frame-refusal test keeps the ordinary protected body.

The existing borrowing contract permits shared aliases. It requires the caller to keep the valid receiver outside the collections moved or borrowed exclusively by the sort. Copy snapshots the boolean after allocation of scratch and transfer of the shorter run, then passes that private receiver to the same concrete comparator. Split chooses the false or true merge loop at the same point and passes the corresponding fixed record. Both invoke the real comparator for each ordered pair. The eligible body can observe only the boolean and the row integers. With an ordinary external C comparator, the address of the original shared receiver is observable. A C witness checks that address, callback count, both owners' identities and their order. Deliberately substituting a copy on this excluded path fails its first comparison.

The focused run exercised both directions of merge with 32- and 64-bit Villanelle sizes, at -O0 and -O2. Each of three binaries had 50 normal owning cases and four deterministic allocation refusals. The refusals cover both the consuming append and the half-workspace, for the eligible and stateful comparators. Empty-left, empty-right and both-empty cases record zero callbacks and zero allocations. A stateful C callback, a delegated callback, an escaping reference and a two-field receiver stayed on their general paths. Separate source cases cover an empty receiver, a nonboolean receiver and a computed boolean. Five edits to the live typed record definitions independently disable the optimization. The timing consumer has 2,367 revalidated certificates and two oracle/erased runs. The C witness consumer has 3,071 revalidated certificates. An ordinary compiler emitted byte-identical modules to the frozen baseline for both consumers at both widths.

## Replay

From this directory, verify the archive, extract it and run the independent data checks. Linux `sha256sum` and macOS `shasum -a 256` accept the same manifest.

```sh
sha256sum -c records.sha256
mkdir records
tar -xzf records.tar.gz -C records
python3 verify_evidence.py records
```

The archive holds the complete generated LLVM and C headers, independent per-job CSVs, raw pairs of eight-character hexadecimal owner IDs, exact machine symbols and disassembly, the original harness sources, generated instrumented source, compiler diff and hosted recipes. `records/MANIFEST.sha256` covers every archived file. The compiler source patch applies to `df3fa486cf1b3b687e799d9acd18e0d8c554807b`. Keep the Rails fixtures in their checked-in locations for source import resolution. Timing manifests use the portable filename `rust.rs` for the frozen input. Environment summaries retain model, target, toolchains and affinity. Certificate summaries include digests of the original hosted reports.

To rebuild the timing and count binaries from the archived compiler output on an x86-64 Linux worker with Rust 1.97.1, clang-15 and GNU binutils, use an empty directory for each run. These commands exercise the checked public sort with independent owner validation. Exact elapsed times depend on the machine.

```sh
study=$PWD
evidence=$study/records
export RUSTUP_TOOLCHAIN=1.97.1 CLANG=clang-15
mkdir timing-replay count-replay
cp "$evidence"/qualification/*-profile-64.ll "$evidence"/qualification/*-64.h timing-replay/
cp "$evidence"/qualification/*-profile-64.ll "$evidence"/qualification/*-64.h count-replay/
(cd timing-replay && bash "$study/timing.sh" "$evidence/source")
python3 check_timing.py timing-replay
(cd count-replay && bash "$study/count_work.sh" "$evidence/source")
cmp count-replay/pairs.sha256 "$evidence/counts/pairs.sha256"
```

The compiler study is an explicit build option. Ordinary builds use the established lowering. The qualified recipe in `records/source/qualified.yml` contains the exact CLI checks, compile flags and selected modes. The frozen C/Rust driver source comes from `ec3d99f8708197bffd2824bb5d4e1d59e0b0f8c7`. The final eligibility change produced the same module and header digests used by both timing and counted jobs. [Compiler source and C controls](https://github.com/apology-is-policy/villanelle/tree/0f15f4954fd7910ba699bf651b7c007f6406078c) · [Final eligibility and refusal checks](https://github.com/apology-is-policy/villanelle/actions/runs/48853086386) · [Raw work and owner pairs](https://github.com/apology-is-policy/villanelle/actions/runs/48853853928)

The first timing run retained the completed 9V45 job. Its two Ubuntu 22.04 companion jobs encountered an older default clang in the separate observer check. The error was `ptr type is only supported in -opaque-pointers mode` followed by `error: expected type`. Pinning clang-15 for that check allowed all three subsequent 9V74 workers to complete. [9V45 result and companion failures](https://github.com/apology-is-policy/villanelle/actions/runs/48852758944) · [Three 9V74 results](https://github.com/apology-is-policy/villanelle/actions/runs/48853089666)

An independent extractor validated all 150 manifest entries, reconstructed the 200 owning witness output lines and reproduced all 144 time medians from the raw trials. Changing one compared owner's ID in the 257-row split run and recomputing both manifests made the independent replay exit 1 with `pairs-257-duplicates-1-split.bin: work or pair order`.

The ordinary build of the study compiler completed the strict repository gate. All 776 Rust tests passed. The CLI suite ran 2,334 cases across 369 files with 1,949 oracle/erased comparisons. The checker validated 3,563 certificates from 37 files and independently validated the same count from their serialized text. The focused run above separately exercised both private compiler modes. [Study source with the ordinary workflow](https://github.com/apology-is-policy/villanelle/tree/de36096e636fdc9121deb30ed1ab1ed33c2c75a8) · [Strict run and full log](https://github.com/apology-is-policy/villanelle/actions/runs/48853487347)
