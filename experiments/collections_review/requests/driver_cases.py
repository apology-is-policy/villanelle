"""Identify the layout and the measured interval by their allocations."""

import math
from pathlib import Path
import struct
import subprocess
import sys
import tempfile


def verify(program, directory, entry_bytes, pair_bytes):
    path = directory / "requests.bin"

    def run(layout="direct", mode=0, phase="full", count=7):
        command = [program, layout, "4", "2", str(mode), phase, path, str(count)]
        return subprocess.run(command, capture_output=True, text=True, timeout=10)

    path.write_bytes(struct.pack("<III", 1, 3, 1))
    # Two deadline buffers and two channels. All vectors fit their
    # first allocation. Each box is consumed and replaced on a move.
    for layout, initial in (("direct", 6), ("boxed", 8), ("packed", 7)):
        for mode in range(3):
            again = 3 if mode else 0
            boxes = 3 if layout == "boxed" else 0
            for phase in ("full", "cycle"):
                result = run(layout, mode, phase)
                assert result.returncode == 0, result
                ns, calls, peak, requested, *fields = result.stdout.strip().split(",")
                assert math.isfinite(float(ns)) and float(ns) >= 0, result
                assert tuple(map(int, fields)) == (0, 133128, 6, 931896, 42), result
                assert int(calls) == again + boxes + (initial if phase == "full" else 0), result
                if phase == "cycle":
                    assert int(requested) == again * pair_bytes + boxes * entry_bytes, result
                    extra = pair_bytes - (entry_bytes if boxes else 0) if again else 0
                    assert int(peak) == extra, result
                else:
                    assert int(requested) >= int(peak) > 0, result

    for bad in (run(layout="other"), run(phase="both"), run(count=0)):
        assert bad.returncode != 0 and not bad.stdout, bad
    path.write_bytes(b"abc")
    bad = run()
    assert bad.returncode != 0 and not bad.stdout, bad
    for client in (0, 4):
        path.write_bytes(struct.pack("<II", 3, client))
        for layout in ("direct", "boxed", "packed"):
            for phase in ("cycle", "full"):
                bad = run(layout, 2, phase)
                assert bad.returncode != 0 and "invalid event" in bad.stderr and not bad.stdout, bad
    print(program.name, "18 allocation profiles and 16 refusals")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(prefix="request-driver-") as work:
        verify(Path(sys.argv[1]).resolve(), Path(work), 72, 96)
