"""A consuming stable partition, compiled Villanelle v2 kernel versus Rust's
`Vec::into_iter` loop, on arm64 macOS.

The kernel is `partition.rails`, the driver `driver.c` and the Rust baseline
`partition.rs`. The inputs are those of `../README.md` (ascending values from
one with a zero at the stopping index; empty, 128 values with no stop, 4,096
values with no stop, a stop at the first, the middle and the last value),
and 4,096 pseudorandom values in 1..=4096 with no stop, which the driver,
the baseline and this script draw alike, a new input for each partition.
The limit is n / 2 + 1. Each input is partitioned by the three shapes of
the kernel: `partition` consumes the source by `take`, as the corpus library
does, `indexed` reads it by index and copies the rest after a stop one value
at a time, and `bulk` reads it by index and takes the rest by `split_off`.
Rust collects the values after a stop into a vector of their own; the case
`kept` times `partition` beside a loop in Rust that gives back the rest of its
source, as `take` leaves it. Both binaries time REPETITIONS
partitions (scaled up for short inputs), each a call through a function
pointer the compiler cannot see through, consuming an input made before the
timer starts; the results are read and freed after it. Every result of every
trial is checked against this script's own partition: the first one's
alternative, lengths and current value, and a digest of all of them. The
building, the counting of allocations, the interleaved trials and the
results are those of `experiments/v2_measure.py`, alike for every kernel.

Usage (from the repository root):
    python3 -B experiments/partition/v2/measure.py VN2 experiments/partition/results/v2
"""
import functools
from pathlib import Path
import sys

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent.parent))
import v2_measure  # noqa: E402

MASK = (1 << 64) - 1
# name: (n, stop, values)
INPUTS = {
    "empty": (0, 0, "ascending"),
    "full/128": (128, 128, "ascending"),
    "full/4096": (4096, 4096, "ascending"),
    "stop-first/4096": (4096, 0, "ascending"),
    "stop-middle/4096": (4096, 2048, "ascending"),
    "stop-last/4096": (4096, 4095, "ascending"),
    "random/4096": (4096, 4096, "random"),
}
OPERATIONS = ("partition", "kept", "indexed", "bulk")
CASES = {f"{operation} {name}": (operation, *shape)
         for operation in OPERATIONS for name, shape in INPUTS.items()}


def scaled(n, repetitions):
    """Partitions per run: REPETITIONS for 4,096 values, more for fewer."""
    if repetitions == 1:
        return 1
    return repetitions * 4096 // max(n, 16)


def inputs(n, stop, values, count):
    state, out = 1, []
    for _ in range(count if values == "random" else 1):
        drawn = []
        for i in range(n):
            if values == "random":
                state = (state * 6364136223846793005 + 1442695040888963407) & MASK
                drawn.append((state >> 33) % n + 1)
            else:
                drawn.append(i + 1)
        if stop < n:
            drawn[stop] = 0
        out.append(drawn)
    return out


def partition(values, limit):
    """(alternative, left, right, current, remaining): 0 split, 1 stopped."""
    left, right = [], []
    for index, value in enumerate(values):
        if value == 0:
            return 1, left, right, value, values[index + 1:]
        (left if value < limit else right).append(value)
    return 0, left, right, 0, []


def hash_of(values):
    h = 14695981039346656037
    for value in values:
        h = ((h ^ value) * 1099511628211) & MASK
    return h


def digest(result):
    tag, left, right, current, remaining = result
    return (tag + 3 * hash_of(left) + 5 * hash_of(right) + 7 * current
            + 11 * hash_of(remaining)) & MASK


@functools.lru_cache(maxsize=None)
def expected(n, stop, values, count):
    limit = n // 2 + 1
    results = [partition(drawn, limit) for drawn in inputs(n, stop, values, count)]
    total = sum(digest(result) for result in results)
    if values != "random":
        total *= count
    tag, left, right, current, remaining = results[0]
    first = (tag, len(left), len(right), len(remaining), current)
    return first, total & MASK


def arguments(case, repetitions):
    operation, n, stop, values = CASES[case]
    return str(n), str(stop), values, str(scaled(n, repetitions))


def villanelle_arguments(case, repetitions):
    operation = CASES[case][0]
    return ("partition" if operation == "kept" else operation, *arguments(case, repetitions))


def rust_arguments(case, repetitions):
    return ("kept" if CASES[case][0] == "kept" else "collected", *arguments(case, repetitions))


def check(case, repetitions, fields):
    _, n, stop, values = CASES[case]
    *first, sum_ = map(int, fields)
    got = (tuple(first), sum_)
    want = expected(n, stop, values, scaled(n, repetitions))
    assert got == want, (case, got, want)


v2_measure.main(__doc__.split("\n\n")[0], HERE, "partition.rails", "driver.c", "partition.rs",
                list(CASES), {"villanelle": villanelle_arguments, "rust": rust_arguments}, check, 256)
