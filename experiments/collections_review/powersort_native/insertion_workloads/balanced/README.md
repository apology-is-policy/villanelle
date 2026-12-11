# Balanced replay of the remaining sort timings

Six distinct inputs missed the directed insertion candidate’s same-algorithm threshold in
the [108-input study](../README.md). This replay includes those six and a 4,096-row duplicate
control. Six implementations run a six-order schedule six times. Each method occupies every
position six times and follows each other method six times within a round. A warm-up round
precedes the 36 timed rounds. Both link layouts use the same public sort and verify the
result, byte contents, original owner and stable order of every row. Preparation and observation
remain outside the timed interval. The 9,324 measured batches including warm-up contain
1,379,952 fully checked sorts.

| Processor and order | Source cases over 1.2× / 7 | Directed cases over 1.2× / 7 | Worst source | Worst directed |
| --- | ---: | ---: | ---: | ---: |
| EPYC 9V74, normal first | 1 | 2 | 1.272 | 1.259 |
| EPYC 9V74, variants first | 1 | 1 | 1.265 | 1.258 |
| Xeon 6975P-C, normal first | 0 | 1 | 1.109 | 1.253 |
| Xeon 6975P-C, variants first | 0 | 0 | 1.034 | 1.162 |
| Neoverse V3, normal first | 1 | 0 | 1.207 | 1.155 |
| Neoverse V3, variants first | 0 | 0 | 1.196 | 1.143 |

The directed candidate exceeded 1.2 times its matched Rust in four of 42 combinations.
Three were reverse input of size 31, where the dynamically counted insertion entry was
never reached. On random descending input of size 4,096 the EPYC ratios were 1.244 and
1.179 in the two layouts. The remaining cases keep the full-sort exit open. Investigate
natural-run detection and row reversal on the 31-row path, and the complete insertion
and merge path on random input. The public algorithm and workspace remain as chosen.

Run `python3 summarize.py` in this directory to verify the schedule and reproduce the
[42 ratios](summary.csv). Rust 1.97.1 and Clang used native CPU optimization at level 3.
The [pinned workflow](https://github.com/apology-is-policy/villanelle/blob/df40958320e3946d47a4cf5e176d430b7da683d9/.github/workflows/v2.yml)
retrieves the frozen compiler output, builds each alternative, pins a logical CPU and
retains the driver, toolchain versions and disassemblies. [Raw run](https://github.com/apology-is-policy/villanelle/actions/runs/48840413372)
and [dynamic insertion counts](https://github.com/apology-is-policy/villanelle/actions/runs/48837336328).
