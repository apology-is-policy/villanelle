"""Check native request tables against the same examples as both interpreters."""

from collections import Counter
import math
from pathlib import Path
import re
import struct
import subprocess
import sys
import tempfile

import driver_cases

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent.parent))
import v2_measure

PROGRAMS = ("villanelle", "villanelle-counted", "rust", "rust-counted")
LAYOUTS = ("direct", "boxed", "packed")
MASK = (1 << 64) - 1


def examples(layout):
    text = (HERE / (layout + ".rails")).read_text()
    return re.findall(r"^//! run execute\((\d+), (\d+), (\d+), \[([\d, ]*)\], false\)"
                      r" => done (.*)$", text, re.MULTILINE)


def validate(result, expected, repetitions, counted, phase):
    if expected is None:
        assert result.returncode != 0 and "invalid event" in result.stderr and not result.stdout, result
        return
    assert result.returncode == 0, result
    ns, calls, peak, requested, *fields = result.stdout.strip().split(",")
    assert math.isfinite(float(ns)) and float(ns) >= 0, result
    a, b = expected
    assert tuple(map(int, fields)) == (0, a, b, a * repetitions & MASK, b * repetitions & MASK), result
    costs = tuple(map(int, (calls, peak, requested)))
    if counted:
        count, high, size = costs
        assert count >= 0 and size >= high >= 0, result
        assert (count == 0) == (size == 0), result
        if phase == "full":
            assert high > 0, result
    else:
        assert costs == (0, 0, 0), result


def check(directory, program, cases):
    counts = Counter()
    path = directory / "commands.bin"
    counted = program.endswith("-counted")
    for n, active, mode, items, result in cases:
        words = [int(x) for x in items.split(", ") if x]
        path.write_bytes(struct.pack(f"<{len(words)}I", *words))
        expected = None
        if result != "invalid {}":
            match = re.fullmatch(r"done \{(\d+), (\d+)\}", result)
            assert match, result
            expected = tuple(map(int, match.groups()))
        for layout in LAYOUTS:
            for phase in ("full", "cycle"):
                args = [layout, n, active, mode, phase, path, "7"]
                run = subprocess.run([directory / program, *args], capture_output=True,
                                     text=True, timeout=10)
                validate(run, expected, 7, counted, phase)
                counts[layout, phase, expected is None] += 1
    assert counts == {(layout, p, bad): 42 if bad else 30 for layout in LAYOUTS
                      for p in ("cycle", "full") for bad in (False, True)}, counts
    print(program, "matched", sum(counts.values()), "cases", flush=True)


def main(vn2):
    scripts = examples("direct")
    assert len(scripts) == 72 and all(examples(k) == scripts for k in LAYOUTS)
    with tempfile.TemporaryDirectory(prefix="requests-check-") as work:
        directory = Path(work)
        v2_measure.build(vn2, HERE, "service.rails", "driver.c", "service.rs", directory)
        driver_cases.verify(directory / "villanelle-counted", directory, 72, 96)
        driver_cases.verify(directory / "rust-counted", directory, 64, 88)
        for program in PROGRAMS:
            check(directory, program, scripts)


if __name__ == "__main__":
    main(Path(sys.argv[1]).resolve())
