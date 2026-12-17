"""Store a job inline in an ID map, behind a slot index, or in a box."""

from functools import lru_cache
from pathlib import Path
import sys

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent.parent))
import v2_measure

CHURN = 16384
MASK = (1 << 64) - 1
CASES = {f"{layout} {q} {steady}": (layout, q, steady)
         for q in (0, 4) for steady in (16, 1024, 1025, 8192)
         for layout in ("inline", "indexed", "boxed")}


@lru_cache(maxsize=None)
def expected(q, steady):
    # With FIFO replacement the slot for id k is exactly k mod steady.
    state = 1729
    values = []
    total = 0
    for i in range(steady + CHURN):
        state = (state * 6364136223846793005 + 1442695040888963407) & MASK
        priority = state >> 32
        values.append(i + priority + (priority & 255) + i % steady)
        if i >= steady:
            total += values[i - steady]
            for j in range(q):
                total += values[i - ((priority + 7919 * j) % steady)]
    return total & MASK


def arguments(case, repetitions):
    layout, q, steady = CASES[case]
    return layout, str(q), str(steady), str(repetitions)


def check(case, repetitions, fields):
    _, q, steady = CASES[case]
    tag, first, total = map(int, fields)
    want = expected(q, steady)
    assert (tag, first, total) == (0, want, (want * repetitions) & MASK), (case, fields, want)


v2_measure.main(__doc__, HERE, "directory.rails", "driver.c", "directory.rs",
                list(CASES), arguments, check, 4)
