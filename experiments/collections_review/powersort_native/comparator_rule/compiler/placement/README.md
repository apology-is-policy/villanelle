# When to copy the comparator setting during run preparation

Copying the comparator's Boolean field before the first eligible helper call was faster overall than delaying the copy until the insertion loop. The early copy met the 1.2× target on 646 of 648 workload measurements against the matching original Rust run scan. The late copy met it on 628 and the ordinary compiler on 560. Keep the early copy experimental. The maximum early-copy time was 1.228× the original Rust Powersort, 1.330× the split-scan Rust Powersort and 5.971× Rust's standard stable sort. The all-workload exit remains open. [Source and workflow](https://github.com/apology-is-policy/villanelle/blob/8444e67880127046b975ed67841fb569cf5539e1/.github/workflows/v2.yml) · [Hosted run](https://github.com/apology-is-policy/villanelle/actions/runs/48782893208)

| Compiler | Within 1.2× original Rust Powersort | Within 1.2× split-scan Rust Powersort | Within 1.2× Rust standard stable sort |
| --- | ---: | ---: | ---: |
| Ordinary | 560/648 | 431/648 | 390/648 |
| Early copy | 646/648 | 604/648 | 400/648 |
| Late copy | 628/648 | 493/648 | 399/648 |

Each pair below gives the ratio of sort times in ordinary-first and variants-first link order. Values below one favor the candidate. The geometric mean weighs all 108 workload medians equally. The last column gives object text bytes in ordinary / early / late order, including cold text.

| CPU, compiler | Early / ordinary geomean | Late / ordinary geomean | 32,768 mixed runs ascending, early / ordinary | Text bytes |
| --- | ---: | ---: | ---: | ---: |
| EPYC 9V74, Clang 15.0.7 | 0.910 / 0.931 | 0.981 / 0.981 | 0.698 / 0.679 | 7,347 / 7,507 / 7,459 |
| EPYC 7763, Clang 18.1.3 | 0.908 / 0.899 | 0.969 / 0.955 | 0.780 / 0.738 | 7,180 / 7,292 / 7,276 |
| Neoverse V3, Clang 18.1.3 | 0.956 / 0.930 | 1.021 / 0.972 | 0.919 / 0.880 | 5,240 / 5,388 / 5,364 |

The same early-copy LLVM in the preceding five-method run took 1.115–1.345× ordinary on 32,768 mixed-run rows sorted ascending. In the six-method run it took 0.679–0.919×. Both include Neoverse V3 with Clang 18.1.3. On that host, the whole ordinary and early object disassemblies and relocations agreed between runs. On an ordinary-first layout, the six-method early-copy median ranged from 474 to 551 microseconds by its position in the measurement order. The new run changed the number and order of methods in the process and their link addresses. These measurements do not identify which change caused the reversal. [Five-method measurements](../summary.csv) · [Six-method measurements](summary.csv)

The program is an unchanged public Rails consumer of the standard sort and takes a dynamic caller-supplied comparator. Timed outputs were checked off the clock for ordering in both directions, stable permutation, unchanged vector owner and exact heap-string identity. Each of six same-process implementations ran twelve rounds, including a warmup. There were nine lengths from 31 to 32,768, both sides of the 32-row preparation boundary, and six patterns including equal, random, duplicate-heavy and mixed natural runs. The two Rust Powersorts use identical scheduling and merge logic. The original, labeled `rust_original`, tests the observed direction against the first pair inside one natural-run scan loop. The alternate, labeled `rust_matched`, splits that scan into ascending and descending loops. Rust's standard stable `sort_by` is a third comparison. The first-read compiler and insertion-loop compiler both received unchanged headers and certificate text. The focus additionally tested an external comparator that observes its original shared receiver by address, at word widths 32 and 64 and optimization levels 0 and 2. [Public program and reference sources](https://github.com/apology-is-policy/villanelle/tree/a21859a8217b5991710c3e5c92d384811d41b1e8/experiments/collections_review/powersort_native) · [Focus tests in the placement build](https://github.com/apology-is-policy/villanelle/blob/8444e67880127046b975ed67841fb569cf5539e1/v2/tests/immutable_receiver.rs)

| Generated LLVM | Uncompressed SHA-256 |
| --- | --- |
| Ordinary | `01bf59b72adc7b51c4205c7bf68135b5191726f2eba510bce07edb67052d3fa6` |
| Early copy | `9a126854ac92ab8952688ec92a985becae81718e13c5082b3a294e1488298a78` |
| Late copy | `4e2f3eda2447dc1ae7eb83dc7342ee3e16daf66d292b04ea1d73d0539cbe1639` |

## Work, safety and compilation cost

A separate run instrumented the ordinary and early-copy objects and both Rust Powersorts. All 132 workload cases on each of three hosts matched on comparisons, writes of owning rows, scratch rows, peak pending runs, pushes, pops, allocation count, requested bytes, peak live bytes and frees. Both Rust preparations matched the early-copy and ordinary Rails for every counter. At 32,768 rows the maximum measured scratch held 16,384 rows. Across the campaign the largest pending stack was 10 runs, traffic reached 998,283 owning-row writes, and the maximum allocation request total was 524,736 bytes. These values are empirical maxima. Both ordinary and early-copy Rails objects also completed 108 sanitizer/ownership cases per host with address, leak and C undefined-behavior checks. The uninstrumented late-copy timing ran ownership and stability checks. Counts and sanitizers for that placement were not measured. [Counter and sanitizer workflow](https://github.com/apology-is-policy/villanelle/actions/runs/48782750822)

| Host compiling generated LLVM | Ordinary median | Early copy median |
| --- | ---: | ---: |
| EPYC 9V45, Clang 15.0.7 | 99.829 ms | 103.215 ms |
| Xeon 6975P-C, Clang 18.1.3 | 116.013 ms | 119.550 ms |
| Neoverse N2, Clang 18.1.3 | 123.384 ms | 127.291 ms |

Clang alternated the order of compilation over fourteen rounds. The table omits the first round and includes startup and object-file writing. Separately, a fresh-process `vn2 emit-llvm` on the checked public sort took median 35.978 ms ordinary and 36.211 ms early. The small fixture took 1.550 and 1.545 ms respectively. The CLI comparison alternated order over 24 rounds and dropped the first. The early compiler passed its full short suite at `6400eab7a474face27868ea6939bddaf77131647`, including 676 Rust tests, 2,324 CLI runs of which 1,939 were compared with erased execution, 89 additional module/generic comparisons, and 3,439 independently revalidated certificates. [Pre-placement strict gate and emission measurements](https://github.com/apology-is-policy/villanelle/actions/runs/48780771371)

Run `python3 -B verify.py | diff -u summary.csv -` in this directory to check the archive and rebuild the timing table. It validates every timing cell, the two 108-case sanitizer output sets per host, all compile-time samples and the independently instrumented work counts. The raw timing data include all executions and their original round, size, pattern, direction and batch. The manifest records a SHA-256 over each original, uncompressed artifact. [Manifest](manifest.csv)
