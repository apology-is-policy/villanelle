"""Compare finding a tube by name in list order and with a separate ordered index."""
from functools import lru_cache
from pathlib import Path
import sys

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent.parent))
import v2_measure

MODES = ("mixed", "hot", "wide")
CASES = {f"{layout} {n} {name}": (layout, n, mode)
         for mode, name in enumerate(MODES)
         for n in ((1, 4, 8, 16, 32, 64, 65, 96, 128, 160, 192, 256, 512, 1024)
                   if mode != 2 else (1, 16, 32, 64, 65, 128, 256, 1024))
         for layout in ("scan", "tree", "front", "build")
         if not (mode == 1 and layout == "build")}
MASK = (1 << 64) - 1


@lru_cache(maxsize=None)
def digest(n, mode):
    def tube(i):
        width = 199 if mode == 2 else 5 + i % 5
        return f"t{i:0{width}d}"

    directory = {tube(i): i + 1 for i in range(n)}
    state, total = 1729, 0
    for i in range(2048):
        state = (state * 6364136223846793005 + 1442695040888963407) & MASK
        word = state >> 32
        number = word // 4 % n + (n if word % 4 == 0 else 0)
        if mode == 1 and i % 16:
            number = 0
        total = (total * 257 + directory.get(tube(number), 0)) & MASK
    return total


def repetitions(case, count):
    if count == 1:  # exactly one call for the separate allocation probe
        return 1
    layout, n, _ = CASES[case]
    return count * (max(1, 512 // n) if layout == "build" else 1)


def arguments(case, count):
    return (*map(str, CASES[case]), str(repetitions(case, count)))


def check(case, count, fields):
    layout, n, mode = CASES[case]
    expected = n if layout == "build" else digest(n, mode)
    want = [0, expected, (expected * repetitions(case, count)) & MASK]
    assert list(map(int, fields)) == want, (case, fields, want)


if __name__ == "__main__":
    v2_measure.main(__doc__, HERE, "names.rails", "driver.c", "names.rs",
                    list(CASES), arguments, check, 8)
