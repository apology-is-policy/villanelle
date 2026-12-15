"""Bytes read as text: the built-in `as_text` of Villanelle v2, compiled,
against `std::str::from_utf8` of Rust on the same bytes.

The kernel is `validate.rails`, the driver `driver.c` and the Rust baseline
`validate.rs`. A case is a pattern of scalars (`ascii`, `latin`, `cjk`,
`emoji`, `mixed`, `late`) and a number of bytes. The building, the counting
of allocations, the interleaved trials and the results are those of
`experiments/v2_measure.py`; a case of fewer bytes is called more often, so
that every run reads the same number of bytes.

Usage (from the repository root):
    python3 -B experiments/bytes_as_text/measure.py VN2 RESULTS
"""
import functools
from pathlib import Path
import sys

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))
import v2_measure  # noqa: E402

MASK = (1 << 64) - 1
LARGEST = 65536
CASES = {f"{pattern} {size}": (pattern, size)
         for pattern in ("ascii", "latin", "cjk", "emoji", "mixed", "late")
         for size in (16, 256, 4096, LARGEST)}
# The two patterns whose scalars differ in width, at a size at which no
# processor measured has learned the widths from the calls before.
FRESH = 1048576
CASES.update({f"{pattern} {FRESH}": (pattern, FRESH) for pattern in ("latin", "mixed")})


def fill(pattern, size):
    """The bytes of a case, as driver.c and validate.rs make them."""
    out = bytearray(size)
    state = 1729
    n = 0
    while n < size:
        state = (state * 6364136223846793005 + 1442695040888963407) & MASK
        r = state >> 33
        width = {"latin": 2 if r % 8 == 0 else 1, "cjk": 3, "emoji": 4,
                 "mixed": 1 + r % 4}.get(pattern, 1)
        if width > size - n:
            width = 1
        if width == 1:
            out[n] = 0x20 + (r >> 8) % 95
        elif width == 2:
            out[n:n + 2] = (0xC3, 0x80 + (r >> 8) % 64)
        elif width == 3:
            out[n:n + 3] = (0xE4 + (r >> 8) % 5, 0x80 + (r >> 16) % 64, 0x80 + (r >> 24) % 64)
        else:
            out[n:n + 4] = (0xF0, 0x9F, 0x98 + (r >> 8) % 4, 0x80 + (r >> 16) % 64)
        n += width
    if pattern == "late" and size > 0:
        out[size - 1] = 0xFF
    return bytes(out)


@functools.lru_cache(maxsize=None)
def expected(pattern, size):
    """The alternative and the number of one call, by Python's decoder."""
    data = fill(pattern, size)
    try:
        data.decode("utf-8")
    except UnicodeDecodeError as error:
        return 1, error.start
    return 0, size


def calls(case, repetitions):
    return max(1, repetitions * LARGEST // CASES[case][1])


def arguments(case, repetitions):
    pattern, size = CASES[case]
    return pattern, str(size), str(calls(case, repetitions))


def check(case, repetitions, fields):
    tag, number, total = map(int, fields)
    want = expected(*CASES[case])
    assert (tag, number) == want, (case, fields, want)
    assert total == (sum(want) * calls(case, repetitions)) & MASK, (case, fields, want)


v2_measure.main(__doc__.split("\n\n")[0], HERE, "validate.rails", "driver.c", "validate.rs",
                list(CASES), arguments, check, 2000)
