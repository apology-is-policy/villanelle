"""A consuming rotation (split before n / 3, then join the suffix and the
prefix), compiled Villanelle v2 kernel versus Rust's flat `split_off` and
`extend`, on arm64 macOS.

The kernel is `rotate.rails`, the driver `driver.c` and the Rust baseline
`rotate.rs`. The inputs are the values 0..n for the n of `../README.md`
(128 and 4,096), and none and 65,536 values too. Each input is rotated by
the three shapes of the kernel: `rotate` splits and joins by `take`, as the
corpus library does, `indexed` copies by index, and `bulk` splits by
`split_off` and joins by `append`, as Rust does with `split_off` and
`extend` (`flat` in `rotate.rs`). The cases `rotate-same` time `rotate`
against the same algorithm written in Rust (`same` in `rotate.rs`). Both binaries time
REPETITIONS rotations (scaled to the length of the input), each a call
through a function pointer the compiler cannot see through, consuming an
input made before the timer starts; the results are read and freed after it.
Every result of every trial is checked against this script's own rotation:
the first one's alternative, length and digest, and the sum of the digests
of all of them. The building, the counting of allocations, the interleaved
trials and the results are those of `experiments/v2_measure.py`, alike for
every kernel.

Usage (from the repository root):
    python3 -B experiments/sequence_storage/v2/measure.py VN2 experiments/sequence_storage/results/v2
"""
import functools
from pathlib import Path
import sys

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent.parent))
import v2_measure  # noqa: E402

MASK = (1 << 64) - 1
SIZES = {"rotate": (0, 128, 4096, 65536), "indexed": (0, 128, 4096, 65536),
         "bulk": (0, 128, 4096, 65536), "rotate-same": (0, 128, 4096, 65536)}
CASES = {f"{operation} {n}": (operation, n)
         for operation, sizes in SIZES.items() for n in sizes}


def scaled(n, repetitions):
    """Rotations per run: REPETITIONS for 4,096 values, more for fewer."""
    if repetitions == 1:
        return 1
    return max(1, repetitions * 4096 // max(n, 16))


def digest(values):
    h = 14695981039346656037
    for value in values:
        h = ((h ^ value) * 1099511628211) & MASK
    return h


@functools.lru_cache(maxsize=None)
def expected(n, count):
    at = n // 3
    rotated = list(range(at, n)) + list(range(at))
    first = digest(rotated)
    return (0, n, first), (first * count) & MASK


def villanelle_arguments(case, repetitions):
    operation, n = CASES[case]
    return operation.removesuffix("-same"), str(n), str(scaled(n, repetitions))


def rust_arguments(case, repetitions):
    operation, _ = CASES[case]
    baseline = "same" if operation.endswith("-same") else "flat"
    return (baseline, *villanelle_arguments(case, repetitions)[1:])


def check(case, repetitions, fields):
    _, n = CASES[case]
    tag, length, first, sum_ = map(int, fields)
    got = ((tag, length, first), sum_)
    want = expected(n, scaled(n, repetitions))
    assert got == want, (case, got, want)


v2_measure.main(__doc__.split("\n\n")[0], HERE, "rotate.rails", "driver.c", "rotate.rs",
                list(CASES), {"villanelle": villanelle_arguments, "rust": rust_arguments},
                check, 256)
