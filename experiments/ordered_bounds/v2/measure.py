"""Ordered queries of the compiled Villanelle v2 kernel versus Rust's
`slice::partition_point`, on arm64 macOS.

The kernel is `bounds.rails`. `vn2 check` must accept it and `vn2 test` must
run its directives in the oracle; `vn2 emit-llvm` and `vn2 emit-c` give the
module and its C interface, which `driver.c` calls. The Rust baseline is
`bounds.rs`. Each case is an operation, a length and the needles: one of the
four needles of `../measure.py` in every query, or a sequence drawn by a
generator that the driver, the baseline and this script share, so that the
branches of the search are not learnt from one needle repeated. Both binaries
make the needles before the timer starts, and time REPETITIONS queries, each
a call through a function pointer the compiler cannot see through (the
module's exported control, and the Rust query, which inlines
`partition_point`); input construction and output are outside the timer.
Every result of every trial is checked against Python's `bisect`: the first
query's index and value, and a sum over all queries. The building, the
counting of allocations, the interleaved trials and the results are those of
`experiments/v2_measure.py`, alike for every kernel.

Usage (from the repository root):
    python3 -B experiments/ordered_bounds/v2/measure.py VN2 experiments/ordered_bounds/results/v2
"""
import bisect
import functools
from pathlib import Path
import sys

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent.parent))
import v2_measure  # noqa: E402

OPERATIONS = ("lower_bound", "upper_bound", "first_equal", "library_lower_bound")

CASES = {}
for n in (0, 8, 128, 4096, 1 << 20):
    for name, needles in (("early", "0"), ("middle", str(n // 6)),
                          ("last", str(max(0, (n - 1) // 3))), ("missing", str(n // 3 + 1)),
                          ("random", "random")):
        for operation in OPERATIONS:
            CASES[f"{operation}/{n}-{name}"] = (operation, n, needles)


def needles_of(n, needles, repetitions):
    if needles != "random":
        return [int(needles)] * repetitions
    state, out = 1, []
    for _ in range(repetitions):
        state = (state * 6364136223846793005 + 1442695040888963407) % (1 << 64)
        out.append((state >> 33) % (n // 3 + 2))
    return out


def answer(operation, values, needle):
    if operation == "upper_bound":
        return bisect.bisect_right(values, needle), -1
    index = bisect.bisect_left(values, needle)
    if operation == "first_equal" and index < len(values) and values[index] == needle:
        return index, needle
    return index, -1


@functools.lru_cache(maxsize=None)
def expected(operation, n, needles, repetitions):
    """The first query's index and value, and the sum over all queries."""
    values = [i // 3 for i in range(n)]
    asked = needles_of(n, needles, repetitions)
    first = answer(operation, values, asked[0])
    if needles != "random":
        return first, (repetitions * (first[0] + first[1] + 1)) % (1 << 64)
    total = 0
    for needle in asked:
        index, value = answer(operation, values, needle)
        total += index + value + 1
    return first, total % (1 << 64)


def arguments(case, repetitions):
    operation, n, needles = CASES[case]
    return operation, str(n), needles, str(repetitions)


def check(case, repetitions, fields):
    index, value, total = fields
    got = ((int(index), int(value)), int(total))
    want = expected(*CASES[case], repetitions)
    assert got == want, (case, got, want)


v2_measure.main(__doc__.split("\n\n")[0], HERE, "bounds.rails", "driver.c", "bounds.rs",
                list(CASES), arguments, check, 200_000)
