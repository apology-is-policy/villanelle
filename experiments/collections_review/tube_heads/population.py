"""Check the two population windows in both languages."""
from collections import Counter
import json
import math
from pathlib import Path
import platform
import subprocess
import sys
import tempfile

import check

SOURCE = check.HERE / "population.rails"
MASK = (1 << 64) - 1
# Short retirement intervals can fit inside one microsecond on Darwin.
CLOCK = "CLOCK_MONOTONIC_RAW" if platform.system() == "Darwin" else "CLOCK_MONOTONIC"


def examples():
    source = SOURCE.read_text()
    cases = check.CASES.findall(source)
    assert len(cases) == source.count("//! run ") == 189
    for layout, peak, high, names, words, first, last in cases:
        yield (int(layout), int(peak), int(high), json.loads(names), json.loads(words),
               (int(first), int(last)) if first else None)


def validate(result, expected, repetitions, counted, phase, words):
    # A counted creation starts empty and ends with a live directory.
    # Retirement and full runs use the existing observation checks.
    if expected is None or not counted or phase == "full" or words[1] == 1:
        check.validate(result, expected, repetitions, counted, phase)
        return
    assert phase == "work" and words[1] == 0
    assert result.returncode == 0 and not result.stderr, result
    ns, *data = result.stdout.strip().split(",")
    assert math.isfinite(float(ns)) and float(ns) >= 0
    calls, high, requested, a, b, sa, sb, before, after = map(int, data)
    assert (a, b) == expected
    assert (sa, sb) == (a * repetitions & MASK, b * repetitions & MASK)
    assert before == 0 and calls > 0 and requested >= high >= after > 0


def verify(directory, binary):
    totals = Counter()
    path = directory / "commands.bin"
    for layout, peak, high, names, words, expected in examples():
        check.encode(path, peak, high, names, words)
        for phase in ("work", "full"):
            cmd = (directory / binary, str(layout), phase, path, "3")
            result = subprocess.run(cmd, text=True, capture_output=True, timeout=15)
            validate(result, expected, 3, binary.endswith("-counted"), phase, words)
            totals["refused" if expected is None else "accepted"] += 1
    assert totals == {"accepted": 240, "refused": 138}, totals
    print(binary, totals["accepted"], "accepted", totals["refused"], "refused")


def build(vn2, directory):
    check.build_pair(vn2, directory, SOURCE, ["--cfg", "population"], verify, clock=CLOCK)


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(prefix="tube-population-") as work:
        build(Path(sys.argv[1]).resolve(), Path(work))
