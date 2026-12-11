# Stable sort with a typed comparator

Run the following commands in this directory to check the original ledgers
and reproduce all 144 timing medians. The archive includes the generated
LLVM modules, headers, raw row-identity pairs, movement counts and timing
samples. The verifier checks the individual files and compares the paired
observations. The [full benchmark and
source](https://github.com/apology-is-policy/villanelle/tree/4e4e7ee7a162b3a7d23f20280808e4464512b69b/experiments/collections_review/merge_rule_eligibility)
also provide the native rebuild commands.

```sh
sha256sum -c records.sha256
mkdir records
tar -xzf records.tar.gz -C records
python3 verify_evidence.py records
```

The measured workload sorts 4,096 random owning rows in descending order.
A private compiler prototype copied a read-only direction field once per
nonempty merge. Another version selected a separate merge loop for each
direction. With Clang 15.0.7 on three AMD EPYC 9V74 runners, across six link
placements, the first used 0.885–0.933 times the ordinary program’s time,
and the second 0.905–0.927. On an AMD EPYC 9V45 the first took
1.021–1.063 times the ordinary time and the second 0.999–1.032. The two
companion jobs of the 9V45 workflow failed to obtain the requested compiler;
the 9V45 measurements are from its successful first job. [Three-runner
cohort](https://github.com/apology-is-policy/villanelle/actions/runs/48853089666)
and [9V45 job](https://github.com/apology-is-policy/villanelle/actions/runs/48852758944/job/150222352091)

The three emitted programs and matched Rust used the same 64,769 ordered
comparisons, 108,145 row writes, 2,048 scratch rows, 127 stack pushes and pops,
and three allocation requests for 65,728 bytes. Every compared pair of
original row identities agreed. The C caller also observed comparator
identity, which excludes forwarding an external or stateful comparator to a
copy. Both allocation refusal points still occur in order. The ordinary
compiler remains the default. [Qualification
run](https://github.com/apology-is-policy/villanelle/actions/runs/48853086386)
and [counted public sorts](https://github.com/apology-is-policy/villanelle/actions/runs/48853853928)
