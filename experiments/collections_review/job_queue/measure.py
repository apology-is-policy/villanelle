"""The ready queue of a work queue as a binary heap, as a generic heap that
moves its items by exchanges, as the heap of the library, which holds the
moving item, and as the built-in ordered map, compiled Villanelle v2 against
the same four in Rust.

The kernel is `queue.rails`, the driver `driver.c` and the Rust baselines
`queue.rs`. A case is a structure (`heap`, `swaps`, `held`, `map`), a pattern
of priorities (`random`, `equal`) and the number of jobs the queue holds
while 65,536 more are each inserted with one removal. The building, the
counting of allocations, the interleaved trials and the results are those
of `experiments/v2_measure.py`.

Usage (from the repository root):
    python3 -B experiments/collections_review/job_queue/measure.py VN2 RESULTS
"""
import functools
import heapq
from pathlib import Path
import sys

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent.parent))
import v2_measure  # noqa: E402

MASK = (1 << 64) - 1
CHURN = 65536
EVERY = 4
CASES = {f"{structure} {pattern} {steady}": (structure, pattern, steady)
         for pattern in ("random", "equal") for steady in (16, 1024, 65536)
         for structure in ("heap", "swaps", "held", "map")}


@functools.lru_cache(maxsize=None)
def expected(pattern, steady):
    """The sum of one call, by a heap with lazy deletion."""
    state = 1729
    pris = []
    for _ in range(steady + CHURN):
        state = (state * 6364136223846793005 + 1442695040888963407) & MASK
        pris.append(state >> 32 if pattern == "random" else 1024)
    heap, gone, total = [], set(), 0
    for i, pri in enumerate(pris):
        heapq.heappush(heap, (pri, i))
        if i < steady:
            continue
        if i % EVERY == 0 and i >= steady // 2:
            v = i - steady // 2
            if v not in gone:
                gone.add(v)
                total += v
                continue
        while heap[0][1] in gone:
            heapq.heappop(heap)
        _, least = heapq.heappop(heap)
        gone.add(least)
        total += least
    return total & MASK


def arguments(case, repetitions):
    structure, pattern, steady = CASES[case]
    return structure, pattern, str(steady), str(repetitions)


def check(case, repetitions, fields):
    _, pattern, steady = CASES[case]
    tag, first, total = map(int, fields)
    want = expected(pattern, steady)
    assert (tag, first, total) == (0, want, (want * repetitions) & MASK), (case, fields, want)


v2_measure.main(__doc__.split("\n\n")[0], HERE, "queue.rails", "driver.c", "queue.rs",
                list(CASES), arguments, check, 8)
