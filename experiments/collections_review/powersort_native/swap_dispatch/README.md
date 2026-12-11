# Checked-swap dispatch in the public sort

The sorter imports the original standard ordering module, with the original dynamic comparator and a 32-byte row that owns a unique heap string. A checked swap computes both bounds, distinguishes a self-swap and returns the selected outcome. This study compares how native code delivers that outcome. Both compilers include the RB26 correction. An impossible statement applies at its own position in a control.

The baseline compiler is `36df834f9738ef23861218d29b551c33154f403a`. It includes the typed exchange and explicit join from `123b5946`. The first experiment, `d5f2b8e59edccea91543cb24cd0cfa9dcdb88bee`, forwards a checked miss to the selected decision arm. That block still records its history and runs its disposition. Capturing the swap still returns its normal status. This experiment runs no additional checker search. It evaluates each operand through the same existing emitter.

Both compilers loaded standard source SHA-256 `8544ac6adbc1d250c2be7bf6fe1d98ae8149235b29dc2e56a2ef68d0a17be3ad` from the ordinary consumer, SHA-256 `c10afd8f6f7a026fec7a1ed5fcfdc9f4053b9a63e6bd81ea3d10eca565a10f7d`. They validated the same 2,190 certificates, emitted identical C headers, and passed both public oracle cases. The baseline LLVM SHA-256 is `36163acd0ad4d22ee2d202f82f3264935a8485445c0ad21838e2927adbd1edb9`. Forwarding all swap decisions gives `f2cd790be5677ca0af67d4ae805d91dd5975f7871978aa9bf330bbb5188b4d93`. [Compiled programs and full measurements](https://github.com/apology-is-policy/villanelle/actions/runs/48768616537)

## Whole-sort measurements

Each cell uses the geometric mean of 108 per-workload ratios. Each workload uses the median of eleven retained batches. The two orderings link the candidate object first and second. Both Rails implementations, both optimized Rust Powersort controls and Rust standard stable sort run in the same process, on one pinned CPU. Output validation checks stable rank, each original string address and contents, its length and capacity, and the original vector allocation. The Rust target comparison uses the version with the same original run scan, indexed as `rust_original` in the samples.

| CPU and Clang | Candidate / baseline, candidate linked first and second | Candidate cases within 1.2× matched Rust | Baseline cases within 1.2× matched Rust |
|---|---:|---:|---:|
| Xeon Platinum 8573C, 15 | 1.029 / 0.992 | 102 / 103 | 106 / 104 |
| Xeon 6975P-C, 18 | 0.960 / 0.916 | 104 / 103 | 81 / 70 |
| Neoverse V3, 18 | 0.966 / 0.959 | 105 / 106 | 96 / 104 |
| EPYC 9V45, 15 | 0.964 / 1.018 | 65 / 77 | 39 / 67 |
| EPYC 9V74, 15 | 0.980 / 1.027 | 96 / 99 | 80 / 94 |
| Xeon 6975P-C, 18, repeat | 0.954 / 0.917 | 104 / 104 | 83 / 71 |
| Xeon Platinum 8573C, 18 | 0.984 / 0.979 | 107 / 107 | 108 / 108 |

On the first three hosts, all 132 counted workloads matched the original Rust Powersort for comparisons, row writes, half workspace requested, pending stack peak, pushes, pops, allocation count, requested bytes, peak live bytes and frees. Both native variants also passed the sanitizer runs on 108 workloads per host, covering lengths through 257. Across the original three hosts the largest candidate / Rust standard stable-sort ratio was 6.070, on duplicate-heavy input. [Measured work and sanitizers](https://github.com/apology-is-policy/villanelle/actions/runs/48768616537) · [Independent timings and instruction counts](https://github.com/apology-is-policy/villanelle/actions/runs/48769761606)

The older Intel candidate-first all-equal times regressed by 23.4% across the eighteen equal-key workloads. With objects linked in the opposite order, the difference was 0.7%. An equal-key run executes no swap. At length 4,096 the instruction counts from both objects differed by one on the EPYC and by two on the Xeon. On 4,096 duplicate-heavy inputs the EPYC executed 1,336,569 candidate instructions and 1,510,521 baseline instructions. Its random input executed 1,460,193 and 1,647,856 respectively. The Xeon recorded a similar reduction. Counts use Callgrind, `-O3` and an x86-64-v3 target for both compilers. Native timings use `-march=native` and matched Rust `-C target-cpu=native`. [Instruction profiles](https://github.com/apology-is-policy/villanelle/actions/runs/48769761606)

## Public exchange and compilation cost

The ordinary public exchange accepts arbitrary indices and returns a hit or miss to C. Across three vector lengths, five input distributions and both link orders, every checked exchange returned the verified weighted outcome sum and permutation. Every timed call allocated and freed zero bytes. Each of three entry points occupied all three measurement positions eight times. On EPYC 7763 with Clang 15, broad forwarding took 1.169× and 1.372× the original exchange across the two link orders. The worst cell took 1.562×. On Neoverse N2 with Clang 18, the corresponding ratios were 0.988× and 1.017×. This regression rules out enabling the broad change for every swap decision. [Public exchange comparison](https://github.com/apology-is-policy/villanelle/actions/runs/48770203745)

Standalone CLI emission includes launch and input loading. Across 23 retained alternating pairs, the original and candidate public-sort medians were 39.112 ms and 39.251 ms. The `spend` medians were 2.019 ms and 2.026 ms. A second driver ran seven reordered, deferred and captured cases through the oracle, checker and native harness at both integer widths and at optimization levels 0 and 2. Across eight alternating repetitions the whole driver took median 325.5 ms and 323.1 ms. Substituting the other result arm made it return `changed` on a checked miss. [Standalone emission](https://github.com/apology-is-policy/villanelle/actions/runs/48768616537) · [Repeated native harness and wrong-arm control](https://github.com/apology-is-policy/villanelle/actions/runs/48769273397)

## Reproduction

Run `python3 verify.py > replay.csv` in this directory and compare the result with `summary.csv`. The verifier checks the SHA-256 of every uncompressed measurement, the number of cases and trials, matching Rust work, and the per-cell threshold. `series.csv` identifies the machine, compiler, workflow, raw samples and digest for each series. `instruction-counts.csv` retains the two complete five-case profiles. The CLI and native harness times are in `emission.csv` and `native-harness.csv`.

The whole-sort build and measurement workflow is at `d5f2b8e59edccea91543cb24cd0cfa9dcdb88bee`. The repeated timings and profiles are at `fd52f412a12bb4319b28b81f0d8944a2d293be2a`. The public exchange workflow is at `0b24cbac8cd2ce01e67738e33af1a7c8d454894b`. The reordered and captured controls are at `78e256201d2d2cada6df1c3c542a679fa4813a3b`. Each revision's `.github/workflows/v2.yml` contains its exact source revisions, toolchain, commands and output paths. The original complete sorter and its allocation, movement and Rust controls are in the parent directory.
