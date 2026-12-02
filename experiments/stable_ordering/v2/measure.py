"""A stable sort of records by key, compiled Villanelle v2 kernel versus
Rust's `sort_by_key` and versus the same algorithm written in Rust, on arm64
macOS.

The kernel is `sort.rails`, the driver `driver.c` and the Rust baselines
`sort.rs` (`std`: `sort_by_key`; `same`: the algorithm of the kernel). The
inputs are those of `../README.md` (records whose identity is their index;
mixed keys (index * 37 + 11) % 31, sorted keys index / 3, reversed keys
(n - 1 - index) / 3, equal keys; empty, one record, 128 and 1,024 records),
and pseudorandom keys in 0..n for 1,024 and 16,384 records, which the
driver, the baselines and this script draw alike, a new input for each sort.
Both binaries time REPETITIONS sorts (scaled to the length of the input),
each a call through a function pointer the compiler cannot see through,
consuming an input made before the timer starts; the results are read and
freed after it. Every result of every trial is checked against this
script's own stable sort: the first one's length and digest, and the sum of
the digests of all of them. The building, the counting of allocations, the
interleaved trials and the results are those of `experiments/v2_measure.py`,
alike for every kernel.

Usage (from the repository root):
    python3 -B experiments/stable_ordering/v2/measure.py VN2 experiments/stable_ordering/results/v2
"""
import functools
from pathlib import Path
import sys

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent.parent))
import v2_measure  # noqa: E402

MASK = (1 << 64) - 1
# name: (pattern, n)
INPUTS = {
    "empty": ("mixed", 0),
    "single": ("mixed", 1),
    "mixed/128": ("mixed", 128),
    "mixed/1024": ("mixed", 1024),
    "sorted/1024": ("sorted", 1024),
    "reverse/1024": ("reverse", 1024),
    "equal/1024": ("equal", 1024),
    "random/1024": ("random", 1024),
    "random/16384": ("random", 16384),
}
BASELINES = ("std", "same")
CASES = {f"{baseline} {name}": (baseline, *shape)
         for baseline in BASELINES for name, shape in INPUTS.items()}


def scaled(n, repetitions):
    """Sorts per run: REPETITIONS for 1,024 records, more for fewer, fewer for
    more."""
    if repetitions == 1:
        return 1
    return max(1, repetitions * 1024 // max(n, 16))


def inputs(pattern, n, count):
    state, out = 1, []
    for _ in range(count if pattern == "random" else 1):
        keys = []
        for i in range(n):
            if pattern == "mixed":
                keys.append((i * 37 + 11) % 31)
            elif pattern == "sorted":
                keys.append(i // 3)
            elif pattern == "reverse":
                keys.append((n - 1 - i) // 3)
            elif pattern == "equal":
                keys.append(1)
            else:
                state = (state * 6364136223846793005 + 1442695040888963407) & MASK
                keys.append((state >> 33) % n)
        out.append([(key, i) for i, key in enumerate(keys)])
    return out


def digest(records):
    h = 14695981039346656037
    for key, identity in records:
        h = ((h ^ key) * 1099511628211) & MASK
        h = ((h ^ identity) * 1099511628211) & MASK
    return h


@functools.lru_cache(maxsize=None)
def expected(pattern, n, count):
    # Python's sort is stable, and the identity is the index: an independent
    # check of the order of equal keys.
    digests = [digest(sorted(records, key=lambda record: record[0]))
               for records in inputs(pattern, n, count)]
    total = sum(digests) * (1 if pattern == "random" else count)
    return (n, digests[0]), total & MASK


def villanelle_arguments(case, repetitions):
    _, pattern, n = CASES[case]
    return pattern, str(n), str(scaled(n, repetitions))


def rust_arguments(case, repetitions):
    return (CASES[case][0], *villanelle_arguments(case, repetitions))


def check(case, repetitions, fields):
    _, pattern, n = CASES[case]
    length, first, sum_ = map(int, fields)
    got = ((length, first), sum_)
    want = expected(pattern, n, scaled(n, repetitions))
    assert got == want, (case, got, want)


v2_measure.main(__doc__.split("\n\n")[0], HERE, "sort.rails", "driver.c", "sort.rs",
                list(CASES), {"villanelle": villanelle_arguments, "rust": rust_arguments},
                check, 256)
