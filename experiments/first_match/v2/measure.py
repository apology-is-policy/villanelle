"""First-match search of the compiled Villanelle v2 kernel versus Rust's
`Iterator::find` and `find_map`, on arm64 macOS.

The kernel is `search.rails`, the driver `driver.c` and the Rust baseline
`search.rs`. Each case is a search, a length of the vector 0, 1, ..., n-1 and
the limits: the first value, the last, one past the last (a miss), or a
pseudorandom sequence in 0..=n+1 that the driver, the baseline and this
script draw alike. `find_valid` fails on the reading 127, so with a limit
above it the search ends at 127 with its reason. Both binaries time
REPETITIONS searches, each a call through a function pointer the compiler
cannot see through; the limits and the vector are made before the timer
starts. Every result of every trial is checked against this script's own
search: the first search's code and reason, and the sum of the codes. The
building, the counting of allocations, the interleaved trials and the results
are those of `experiments/v2_measure.py`, alike for every kernel.

Usage (from the repository root):
    python3 -B experiments/first_match/v2/measure.py VN2 experiments/first_match/results/v2
"""
import functools
from pathlib import Path
import sys

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent.parent))
import v2_measure  # noqa: E402

CASES = {}
for operation in ("find", "find_valid"):
    for n in (256, 4096):
        for name, limits in (("first", "0"), ("last", str(n - 1)), ("miss", str(n)),
                             ("random", "random")):
            CASES[f"{operation}/{n}-{name}"] = (operation, n, limits)


def limits_of(n, limits, repetitions):
    if limits != "random":
        return [int(limits)] * repetitions
    state, out = 1, []
    for _ in range(repetitions):
        state = (state * 6364136223846793005 + 1442695040888963407) % (1 << 64)
        out.append((state >> 33) % (n + 2))
    return out


def search(operation, n, limit):
    """The code of one search and its reason, `-` when there is none."""
    for value in range(n):
        if operation == "find_valid" and value == 127:
            return 1_000_000 + len("invalid"), "invalid"
        if value >= limit:
            return value + 1, "-"
    return 0, "-"


@functools.lru_cache(maxsize=None)
def expected(operation, n, limits, repetitions):
    asked = limits_of(n, limits, repetitions)
    first = search(operation, n, asked[0])
    if limits != "random":
        return first, (repetitions * first[0]) % (1 << 64)
    answers = {}
    total = 0
    for limit in asked:
        if limit not in answers:
            answers[limit] = search(operation, n, limit)[0]
        total += answers[limit]
    return first, total % (1 << 64)


def arguments(case, repetitions):
    operation, n, limits = CASES[case]
    return operation, str(n), limits, str(repetitions)


def check(case, repetitions, fields):
    code, reason, total = fields
    got = ((int(code), reason), int(total))
    want = expected(*CASES[case], repetitions)
    assert got == want, (case, got, want)


v2_measure.main(__doc__.split("\n\n")[0], HERE, "search.rails", "driver.c", "search.rs",
                list(CASES), arguments, check, 200_000)
