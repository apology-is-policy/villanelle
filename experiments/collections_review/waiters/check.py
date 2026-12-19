"""Run every embedded case through the four measurement binaries."""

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
LAYOUTS = ("scan", "direct", "ordered")
MASK = (1 << 64) - 1


def check(directory, program, cases):
    counts = Counter()
    trace = directory / "events.bin"
    for name, items, limit, result in cases:
        words = [int(x) for x in items.split(", ") if x]
        trace.write_bytes(struct.pack(f"<{len(words)}I", *words))
        run = subprocess.run([directory / program, name, limit, trace, "7"],
                             capture_output=True, text=True)
        if result == "invalid {}":
            assert run.returncode != 0 and "invalid event" in run.stderr, run
        else:
            assert run.returncode == 0, run
            value = int(result.removeprefix("done {").removesuffix("}"))
            _, calls, peak, requested, tag, digest, total = run.stdout.strip().split(",")
            assert (int(tag), int(digest), int(total)) == (0, value, value * 7 & MASK), run
            active = program.endswith("-counted") and any(w & 1 for w in words)
            if active:
                assert int(calls) > 0 and int(requested) >= int(peak) > 0, run
            else:
                assert (calls, peak, requested) == ("0", "0", "0"), run
        counts[name] += 1
    assert counts == {name: 35 for name in LAYOUTS}, counts
    print(program, "matched", sum(counts.values()), "cases")


def main(vn2):
    cases = re.findall(r"^//! run (\w+)\(\[([\d, ]*)\], (\d+)\) => done (.*)$",
                       (HERE / "waiters.rails").read_text(), re.MULTILINE)
    with tempfile.TemporaryDirectory(prefix="waiter-check-") as scratch:
        directory = Path(scratch)
        v2_measure.build(vn2, HERE, "waiters.rails", "driver.c", "waiters.rs", directory)
        for program in PROGRAMS:
            check(directory, program, cases)


if __name__ == "__main__":
    main(Path(sys.argv[1]).resolve())
