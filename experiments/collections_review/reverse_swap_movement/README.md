# Indexed exchange in a reverse run

The public sort takes one descending run of 31 owning rows, compares 30
pairs and exchanges 15 distinct pairs. It allocates no storage. On an AMD
EPYC 9V74 a whole-row copy shortened the reversal alone in both link
placements. The complete sort took 1.195 and 1.322 times matched Rust.
Ordinary code took 1.253 and 1.272 times Rust in the same placements.
Eliminating the redundant equality check gave 1.232 and 1.272. The public
sort retains its ordinary exchange. Its per-workload 1.2× exit remains open.

The archive contains raw trials, disassembly, allocation and outcome
records, compiler settings and the native test sources. To check the 225
files and replay all 800 medians across the eight workers, run these
commands in this directory.

```sh
sha256sum -c records.sha256
mkdir records
tar -xzf records.tar.gz -C records
(cd records && sha256sum -c MANIFEST.sha256)
python3 summarize.py records/timing/* > medians.csv
```

The native checks exercised 29,580 public exchanges across the tested
configurations. Five complete-sort workloads retained their owner
comparisons and storage counts in all four experimental versions. The
ordinary compiler ran the existing frame and fault cases. Cancellation
on the experimental native modules remains unmeasured. The
[study and build commands](https://github.com/apology-is-policy/villanelle/tree/b5bed9b305078f017464d8b9d10a0d939f67bd08/experiments/collections_review/reverse_swap_movement)
give the per-processor results and both Rust baselines.
