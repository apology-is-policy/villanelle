# Replay on the original EPYC 9V74

The two earlier misses against the original Rust Powersort occurred on an EPYC 9V74 with Clang 15.0.7. On that same model and compiler, the four controlled timings for each case came within 1.2× the original Rust scan. The split-scan Rust comparator still has one miss. For 4,096 random rows sorted descending, the pooled input with early code in the second address slot took **245,042 ns per sort against 203,536 ns**, or **1.203924×**. In the same cell the original Rust scan took 209,768 ns. [Original measurements](https://github.com/apology-is-policy/villanelle/actions/runs/48782893208) · [Controlled replay](https://github.com/apology-is-policy/villanelle/actions/runs/48818956934)

| Size and input | Early/ordinary | Early/original Rust Powersort | Early/split-scan Rust Powersort | Early/Rust std |
| --- | ---: | ---: | ---: | ---: |
| 4,096 duplicates ascending | 0.889–0.899 | 0.965–0.984 | 1.009–1.031 | 3.964–4.105 |
| 4,096 random descending | 0.978–0.985 | 1.158–1.181 | 1.190–1.204 | 2.543–2.626 |
| 32,768 mixed runs ascending | 0.947–0.959 | 1.080–1.118 | 1.103–1.160 | 0.353–0.371 |

One of four requested Ubuntu 22.04 hosts matched the original model and toolchain. Two hosts reported EPYC 7763 and one reported Xeon 6973P-C. Each recorded its CPU and Clang version, and only the matching host built and ran the benchmark. The job checked that the x86 driver, code-placement rules, preparation scripts, schedule, workload and validation scripts matched `5dce722f37457a4290be3e28cad608e7b830843e`. It also verified the three compiler-emitted LLVM hashes, checked both public and hot preparation addresses after linking, and validated every byte and owner in each four-vector batch. [Host receipts](hosts.tsv) · [Workflow source](https://github.com/apology-is-policy/villanelle/blob/808acba4dbd0c09596b31ff25897c76a036d67e2/.github/workflows/v2.yml)

The two raw CSV files contain 9,972 timed trials covering 29,916 checked sorts. Each of the four allocation/position combinations has 108 balanced trials per method and workload. The earlier full-matrix times were 1.228× and 1.205× the original Rust scan. The focused result narrows the evidence on these inputs. It does not show why the older medians differed or establish the full-sort threshold. [All four timing references](comparisons.csv) · [Within-predecessor and within-slot estimates](contrasts.csv)

Run `python3 verify.py | diff -u comparisons.csv -` in this directory to verify the compressed raw bytes, address crossover, recorded schedules, timing strata, exact batch sizes and owner allocation identities, and regenerate each balanced comparison. [Raw files and SHA-256](manifest.csv)
