"""Buried job order with occasional or frequent removal by ticket."""

from collections import deque
from functools import lru_cache
from pathlib import Path
import sys

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent.parent))
import v2_measure

CHURN = 16384
MASK = (1 << 64) - 1
CASES = {f"{layout} {live} {slots} {every}": (layout, live, slots, every)
         for live, slots in ((16, 32), (16, 8192), (1024, 8192), (8191, 8192))
         for every in (0, 16, 1)
         for layout in ("dense", "sparse", "ring")}


def reference(words, live, every):
    q = deque(range(live))
    total, spare = 0, live
    for i, word in enumerate(words):
        if every and i % every == 0:
            slot = word % live
            if slot == spare:
                slot = live
            q.remove(slot)
        else:
            slot = q.popleft()
        q.append(spare)
        spare = slot
        total = (total * 257 + slot) & MASK
    for slot in q:
        total = (total * 257 + slot) & MASK
    return total


@lru_cache(maxsize=None)
def expected(live, every):
    state = 1729
    words = []
    for _ in range(CHURN):
        state = (state * 6364136223846793005 + 1442695040888963407) & MASK
        words.append(state >> 32)
    return reference(words, live, every)


def arguments(case, repetitions):
    return (*map(str, CASES[case]), str(repetitions))


def check(case, repetitions, fields):
    _, live, _, every = CASES[case]
    tag, first, total = map(int, fields)
    want = expected(live, every)
    assert (tag, first, total) == (0, want, (want * repetitions) & MASK), (case, fields, want)


if __name__ == "__main__":
    v2_measure.main(__doc__, HERE, "buried.rails", "driver.c", "buried.rs",
                    list(CASES), arguments, check, 4)
