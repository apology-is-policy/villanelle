"""Check both measurement intervals for all three representations."""

from collections import Counter
from pathlib import Path
import re
import struct
import subprocess
import sys
import tempfile

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent.parent))
import v2_measure

PROGRAMS = ("villanelle", "villanelle-counted", "rust", "rust-counted")
LAYOUTS = ("scan", "direct", "linked")
MASK = (1 << 64) - 1


def check(directory, program, cases):
    counts = Counter()
    trace = directory / "events.bin"
    for n, t, fan, shared, items, result in cases:
        words = [int(x) for x in items.split(", ") if x]
        trace.write_bytes(struct.pack(f"<{len(words)}I", *words))
        for layout in LAYOUTS:
            for phase in ("full", "cycle"):
                args = [layout, n, t, fan, str(int(shared == "true")), phase, trace, "7"]
                run = subprocess.run([directory / program, *args], capture_output=True, text=True)
                if result == "invalid {}":
                    assert run.returncode != 0 and "invalid event" in run.stderr, run
                else:
                    assert run.returncode == 0, run
                    value = int(result.removeprefix("done {").removesuffix("}"))
                    ns, calls, peak, requested, tag, digest, total = run.stdout.strip().split(",")
                    assert tuple(map(int, (tag, digest, total))) == (0, value, value * 7 & MASK), run
                    assert float(ns) >= 0, run
                    if program.endswith("-counted") and phase == "full":
                        assert int(calls) > 0 and int(requested) >= int(peak) > 0, run
                    else:
                        assert (calls, peak, requested) == ("0", "0", "0"), run
                counts[layout, phase] += 1
    assert counts == {(layout, p): 68 for layout in LAYOUTS for p in ("cycle", "full")}, counts
    print(program, "matched", sum(counts.values()), "cases", flush=True)


def cases():
    return re.findall(r"^//! run play\((\d+), (\d+), (\d+), (true|false), \[([\d, ]*)\]\)"
                      r" => done (.*)$", (HERE / "line.rails").read_text(), re.MULTILINE)


def main(vn2):
    scripts = cases()
    with tempfile.TemporaryDirectory(prefix="watches-check-") as scratch:
        directory = Path(scratch)
        v2_measure.build(vn2, HERE, "service.rails", "driver.c", "service.rs", directory)
        for program in PROGRAMS:
            check(directory, program, scripts)


if __name__ == "__main__":
    main(Path(sys.argv[1]).resolve())
