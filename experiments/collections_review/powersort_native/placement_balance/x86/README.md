# The two remaining x86 sort cases

In the preceding six-method comparison, 4,096 duplicate-heavy rows sorted ascending took 1.228× the original Rust Powersort time. Random rows sorted descending took 1.205×. Both misses occurred in the same link placement on an EPYC 9V74 with Clang 15.0.7. [Original measurements](https://github.com/apology-is-policy/villanelle/actions/runs/48782893208)

The two controlled x86 hosts both reported AMD EPYC 7763. The Ubuntu 22.04 host used Clang 15.0.7 and the Ubuntu 24.04 host used Clang 18.1.3. On each host, the two 4,096-row cases met the 1.2× threshold against both Rust Powersort preparations with each code placement and input allocation regime. Rust's standard stable sort was 2.4–4.9× faster on these inputs. The earlier 9V74 misses remain part of the full study. [Source and workflow](https://github.com/apology-is-policy/villanelle/blob/5dce722f37457a4290be3e28cad608e7b830843e/.github/workflows/v2.yml) · [Hosted measurements](https://github.com/apology-is-policy/villanelle/actions/runs/48818420248)

| Size and input | Early/ordinary | Early/original Rust Powersort | Early/split-scan Rust Powersort | Early/Rust std |
| --- | ---: | ---: | ---: | ---: |
| 4,096 duplicates ascending | 0.940–1.015 | 1.035–1.066 | 1.016–1.074 | 4.689–4.854 |
| 4,096 random descending | 0.970–1.019 | 1.030–1.057 | 1.025–1.058 | 2.417–2.569 |
| 32,768 mixed runs ascending | 0.920–0.953 | 1.079–1.104 | 1.069–1.094 | 0.385–0.397 |

Each range covers eight balanced timing cells across the two hosts, crossed code addresses and fresh/pooled input modes. Rust 1.97.1 used the native target CPU, as did the LLVM builds. For 4,096 rows, the original allocating harness ran its canonical four independent owned input vectors in each timed interval. The paired pool uses four complete vectors in each of six slots, and restores each returned vector off the clock. Each sample records four vector and four original owner addresses. The larger control uses one sort per interval. Every returned vector retained its allocation and every owning row was compared against an independently sorted list including original identity. [Code and timer boundaries](../replay.c)

The four files contain 19,944 post-prime timed samples covering 59,832 sorts. Fixed five-method and six-method rotations share the two executables with the independently balanced predecessor design. The code/source symbol checks, 36 predecessor/slot strata, raw SHA-256, canonical batch sizes, unique buffer addresses and all 72 early/ordinary contrasts are reproduced with `python3 ../verify_archive.py` from this directory. The raw `ns` field counts the entire batch. The contrasts give nanoseconds per sort. [Raw bytes and hashes](manifest.csv) · [Time per sort](contrasts.csv)
