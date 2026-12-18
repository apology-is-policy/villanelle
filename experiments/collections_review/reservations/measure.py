"""Look up the next reservation deadline after a touch."""

from functools import lru_cache
import heapq
from pathlib import Path
import sys

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent.parent))
import v2_measure

CHURN = 4096
MASK = (1 << 64) - 1
LAYOUTS = ("rescan", "cached", "indexed")
CASES = {f"{layout} {live} {stride} {mode}": (layout, live, stride, mode)
         for live in (1, 8, 64, 1024)
         for stride in ((1, 17) if live > 17 else (1,))
         for mode in (0, 1, 2)
         for layout in LAYOUTS}


def reference(words, live, stride, mode):
    # The independent model leaves superseded deadlines on a Python heap.
    order = [k * stride % live for k in range(live)]
    assert len(set(order)) == live
    rank = {s: k for k, s in enumerate(order)}
    due = [1 + s % 7 for s in range(live)]
    events = [(due[s], k, s) for k, s in enumerate(order)]
    heapq.heapify(events)
    total = 0
    for i, word in enumerate(words):
        if mode or i % 16 == 0:
            s = events[0][2] if mode == 2 else word % live
            due[s] = i // 3 + 2 + s % 7
            heapq.heappush(events, (due[s], rank[s], s))
        while events[0][0] != due[events[0][2]]:
            heapq.heappop(events)
        deadline, _, first = events[0]
        total = ((total * 257 + first) * 257 + deadline) & MASK
    for s in order:
        total = ((total * 257 + s) * 257 + due[s]) & MASK
    return total


@lru_cache(maxsize=None)
def expected(live, stride, mode):
    state = 1729
    words = []
    for _ in range(CHURN):
        state = (state * 6364136223846793005 + 1442695040888963407) & MASK
        words.append(state >> 32)
    return reference(words, live, stride, mode)


def arguments(case, repetitions):
    return (*map(str, CASES[case]), str(repetitions))


def check(case, repetitions, fields):
    _, live, stride, mode = CASES[case]
    tag, first, total = map(int, fields)
    want = expected(live, stride, mode)
    assert (tag, first, total) == (0, want, (want * repetitions) & MASK), (case, fields, want)


if __name__ == "__main__":
    v2_measure.main(__doc__, HERE, "holds.rails", "driver.c", "holds.rs",
                    list(CASES), arguments, check, 4)
