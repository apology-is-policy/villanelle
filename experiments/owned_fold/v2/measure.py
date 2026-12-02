"""A fold over borrowed readings, compiled Villanelle v2 kernel versus Rust's
loop with `checked_add`, on arm64 macOS.

The kernel is `fold.rails`, the driver `driver.c` and the Rust baseline
`fold.rs`. The readings are ones, with a large first and second reading for
the overflow case and a zero for the offline case; the cases are those of
`../README.md` (empty, the target on the first and on the last reading, the
readings exhausted, the scale offline at reading 128, an overflow at the
second reading), at 256 readings, the last and the exhausted ones at 4,096
too, and pseudorandom targets in 1..=n+1 that the driver, the baseline and
this script draw alike. Both binaries time REPETITIONS folds, each a call
through a function pointer the compiler cannot see through; the readings and
targets are made before the timer starts. Every result of every trial is
checked against this script's own fold: the first fold's end and total, and
a sum over all folds. Each case is measured a second time with the Rust
fold called through the C interface of the compiled kernel (the vector by
reference, the total through the slot of the end), to measure that
interface apart from the code of the fold. The building, the counting of allocations, the
interleaved trials and the results are those of `experiments/v2_measure.py`,
alike for every kernel.

Usage (from the repository root):
    python3 -B experiments/owned_fold/v2/measure.py VN2 experiments/owned_fold/results/v2
"""
import functools
from pathlib import Path
import sys

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent.parent))
import v2_measure  # noqa: E402

LARGEST = (1 << 32) - 1
# name: (n, first, second, zero_at, targets)
CASES = {
    "empty": (0, 0, 0, 0, "1"),
    "target-first/256": (256, 0, 0, 256, "1"),
    "target-last/256": (256, 0, 0, 256, "256"),
    "exhausted/256": (256, 0, 0, 256, "257"),
    "offline-128/256": (256, 0, 0, 128, "1000"),
    "overflow-2/256": (256, LARGEST - 5, 10, 256, str(LARGEST)),
    "random/256": (256, 0, 0, 256, "random"),
    "target-last/4096": (4096, 0, 0, 4096, "4096"),
    "exhausted/4096": (4096, 0, 0, 4096, "4097"),
    "random/4096": (4096, 0, 0, 4096, "random"),
}


def targets_of(n, targets, repetitions):
    if targets != "random":
        return [int(targets)] * repetitions
    state, out = 1, []
    for _ in range(repetitions):
        state = (state * 6364136223846793005 + 1442695040888963407) % (1 << 64)
        out.append((state >> 33) % (n + 1) + 1)
    return out


def readings_of(n, first, second, zero_at):
    readings = [1] * n
    if n > 0 and first:
        readings[0] = first
    if n > 1 and second:
        readings[1] = second
    if zero_at < n:
        readings[zero_at] = 0
    return readings


def fold(readings, target):
    """The end of one fold (0 exhausted, 1 reached, 2 offline, 3 overflow)
    and its total."""
    total = 0
    for reading in readings:
        if reading == 0:
            return 2, total
        if total + reading > LARGEST:
            return 3, total
        total += reading
        if total >= target:
            return 1, total
    return 0, total


@functools.lru_cache(maxsize=None)
def expected(n, first, second, zero_at, targets, repetitions):
    readings = readings_of(n, first, second, zero_at)
    asked = targets_of(n, targets, repetitions)
    ends = {}
    total = 0
    for target in asked:
        if target not in ends:
            ends[target] = fold(readings, target)
        tag, value = ends[target]
        total += 4 * value + tag
    return fold(readings, asked[0]), total % (1 << 64)


# Each case again, with the Rust fold called through the C interface that
# `vn2 emit-c` gives the compiled kernel (`fold.rs`, INTERFACE `slots`).
SLOTS = " (Rust through the C interface)"
CASES.update({name + SLOTS: shape for name, shape in list(CASES.items())})


def villanelle_arguments(case, repetitions):
    n, first, second, zero_at, targets = CASES[case]
    return str(n), str(first), str(second), str(zero_at), targets, str(repetitions)


def rust_arguments(case, repetitions):
    interface = ("slots",) if case.endswith(SLOTS) else ()
    return villanelle_arguments(case, repetitions) + interface


def check(case, repetitions, fields):
    tag, total, sum_ = fields
    got = ((int(tag), int(total)), int(sum_))
    want = expected(*CASES[case], repetitions)
    assert got == want, (case, got, want)


v2_measure.main(__doc__.split("\n\n")[0], HERE, "fold.rails", "driver.c", "fold.rs",
                list(CASES), {"villanelle": villanelle_arguments, "rust": rust_arguments},
                check, 200_000)
