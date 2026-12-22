"""An ordered map from u32 keys to u32 values, compiled Villanelle v2 kernel
versus Rust's sorted vector with binary search, Rust's `BTreeMap` and the
language's own tree written in Rust (`tree.rs`): the workloads of `measure.py` over keys held in the entry.

The kernel is `maps_u32.rails`, the driver `driver_u32.c` and the Rust
baselines `maps_u32.rs`. The keys are i times 2654435769, wrapping, for i below
N, in the shuffled order of `measure.py`; half the probes of `lookup` miss.
The building, the counting of allocations, the interleaved trials and the
results are those of `experiments/v2_measure.py`.

Usage (from the repository root):
    python3 -B experiments/ordered_maps/v2/measure_u32.py VN2 RESULTS
"""
import functools
from pathlib import Path
import sys

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent.parent))
import v2_measure  # noqa: E402

MASK = (1 << 64) - 1
PRIME = 1099511628211
SPREAD = 2654435769
# Calls per run for 4,096 keys, for each REPETITIONS: more for fewer keys.
WEIGHTS = {"insert": 1, "lookup": 4, "scan": 64, "drain": 1}
CASES = {f"{operation} {n} {baseline}": (operation, n, baseline)
         for operation in WEIGHTS for n in (64, 512, 4096, 32768)
         for baseline in ("flat", "btree", "tree")}


def scaled(operation, n, repetitions):
    if repetitions == 1:
        return 1
    return repetitions * WEIGHTS[operation] * 4096 // n


@functools.lru_cache(maxsize=None)
def keys(n):
    out = [(i * SPREAD) & 0xFFFFFFFF for i in range(n)]
    seed = 1729
    for i in range(n - 1, 0, -1):
        seed = (seed * 1664525 + 1013904223) & 0xFFFFFFFF
        j = seed % (i + 1)
        out[i], out[j] = out[j], out[i]
    return out


def answer(operation, n):
    """(alternative, count, total, third) of one call."""
    entries = sorted((key, index) for index, key in enumerate(keys(n)))
    if operation == "insert":
        h = 14695981039346656037
        for key, value in entries:
            for byte in key.to_bytes(4, "little"):
                h = ((h ^ byte) * PRIME) & MASK
            h = ((h ^ value) * PRIME) & MASK
        return 0, n, sum(range(n)), h
    if operation == "lookup":
        even = [i for i in range(n) if i % 2 == 0]
        return 0, len(even), sum(even), 0
    if operation == "scan":
        return 0, n, sum(range(n)), sum(key for key, _ in entries) & MASK
    return 0, n, sum(range(n)), 0


@functools.lru_cache(maxsize=None)
def expected(operation, n, count):
    first = answer(operation, n)
    tag, calls, total, third = first
    one = (tag + calls * PRIME + total * 31 + third) & MASK
    return first, (one * count) & MASK


def villanelle_arguments(case, repetitions):
    operation, n, _ = CASES[case]
    return operation, str(n), str(scaled(operation, n, repetitions))


def rust_arguments(case, repetitions):
    operation, n, baseline = CASES[case]
    return operation, baseline, str(n), str(scaled(operation, n, repetitions))


def check(case, repetitions, fields):
    operation, n, _ = CASES[case]
    *first, sum_ = map(int, fields)
    got = (tuple(first), sum_)
    want = expected(operation, n, scaled(operation, n, repetitions))
    assert got == want, (case, got, want)


v2_measure.main(__doc__.split("\n\n")[0], HERE, "maps_u32.rails", "driver_u32.c", "maps_u32.rs",
                list(CASES), {"villanelle": villanelle_arguments, "rust": rust_arguments},
                check, 16)
