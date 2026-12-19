"""Compare withdrawal from a single tube, preserving every delivery."""

from dataclasses import dataclass
from functools import lru_cache
from pathlib import Path
import struct
import sys
import tempfile

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent.parent))
import v2_measure

CHURN = 4096
MASK = (1 << 64) - 1
LAYOUTS = ("scan", "direct", "ordered")
SIZES = [(n, 1) for n in (1, 8, 32, 64, 128, 256, 512, 1024, 4096)]
SIZES += [(n, 65536 // n) for n in (8, 128, 1024, 4096)]
CASES = {f"{layout} {n} {stride} {mode}": (layout, n, stride, mode)
         for n, stride in SIZES
         for mode in ("take", "mixed", "withdraw")
         for layout in LAYOUTS}


@dataclass
class Work:
    words: list
    digest: int
    probes: int
    moves: int


@lru_cache(maxsize=None)
def prepare(n, stride, mode):
    # The model names clients starting at one. Use the high end of each
    # stride so that the last arrival spans the entire client population.
    clients = [i * stride for i in range(1, n + 1)]
    line = clients.copy()
    words = [2 * key - 1 for key in clients]
    cursor = total = probes = moves = 0
    state = 1729
    for i in range(CHURN):
        state = (state * 6364136223846793005 + 1442695040888963407) & MASK
        if mode == "withdraw" or (mode == "mixed" and i % 16 == 0):
            key = clients[(state >> 32) % n]
            words.append(2 * key)
            at = line.index(key)
            probes += at + 1
        else:
            words.append(0)
            at = cursor % n
            cursor = at + 1
            key = line[at]
        # Replace the chosen item by the tail, then register it again.
        if at != n - 1:
            line[at] = line[-1]
            moves += 1
        line[-1] = key
        words.append(2 * key - 1)
        total = ((total * 257 + key) * 257) & MASK
    total = (total * 257 + cursor) & MASK
    for key in line:
        total = (total * 257 + key) & MASK
    return Work(words, total, probes, moves)


def check(case, repetitions, fields):
    _, n, stride, mode = CASES[case]
    expected = prepare(n, stride, mode).digest
    assert tuple(map(int, fields)) == (0, expected, repetitions * expected & MASK), (case, fields)


def run(directory):
    @lru_cache(maxsize=None)
    def events(n, stride, mode):
        path = directory / f"{n}-{stride}-{mode}.bin"
        words = prepare(n, stride, mode).words
        path.write_bytes(struct.pack(f"<{len(words)}I", *words))
        return path

    def arguments(case, repetitions):
        layout, n, stride, mode = CASES[case]
        return layout, str(n * stride), str(events(n, stride, mode)), str(repetitions)

    v2_measure.main(__doc__, HERE, "waiters.rails", "driver.c", "waiters.rs",
                    list(CASES), arguments, check, 5)


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(prefix="waiter-traces-") as work:
        run(Path(work))
