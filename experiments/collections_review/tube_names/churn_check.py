"""Replay the tube workload's interpreter cases through the measurement driver."""
from collections import Counter
import json
import math
from pathlib import Path
import platform
import re
import struct
import subprocess
import sys
import tempfile

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent.parent))
import v2_measure

MASK = (1 << 64) - 1
CASES = re.compile(
    r"^//! run run_table\((\d+), (\d+), (\d+), (\[.*?\]), (\[.*?\]), (?:true|false)\)"
    r".*? => done (?:invalid \{\}|done \{(\d+), (\d+)\}) trace \[.*\]$", re.M)


def examples():
    source = (HERE / "churn.rails").read_text()
    cases = CASES.findall(source)
    assert len(cases) == source.count("//! run ") == 106
    for layout, peak, stride, names, words, first, last in cases:
        yield (int(layout), int(peak), int(stride), json.loads(names), json.loads(words),
               (int(first), int(last)) if first else None)


def encode(path, peak, stride, names, words):
    with path.open("wb") as stream:
        stream.write(struct.pack("<4I", peak, stride, len(names), len(words)))
        for name in names:
            data = name.encode()
            stream.write(struct.pack("<I", len(data)))
            stream.write(data)
        stream.write(struct.pack(f"<{len(words)}I", *words))


def validate(output, expected, repetitions, counted, phase):
    if expected is None:
        assert (output.returncode, output.stdout, output.stderr) == (1, "", "invalid event\n"), output
        return
    assert output.returncode == 0 and not output.stderr, output
    ns, *data = output.stdout.strip().split(",")
    assert math.isfinite(float(ns)) and float(ns) >= 0, output
    calls, high, requested, a, b, sa, sb, before, after = map(int, data)
    assert (a, b) == expected, output
    assert (sa, sb) == (a * repetitions & MASK, b * repetitions & MASK), output
    assert min(calls, high, requested, before, after) >= 0, output
    assert requested >= high >= after - before, output
    assert (calls == 0) == (requested == 0), output
    if not counted:
        assert (calls, high, requested, before, after) == (0, 0, 0, 0, 0), output
    elif phase == "work":
        assert before > 0 and after > 0, output
    else:
        assert high > 0 and before == after == 0, output


def check(directory, binary):
    totals = Counter()
    path = directory / "commands.bin"
    for layout, peak, stride, names, words, expected in examples():
        encode(path, peak, stride, names, words)
        for phase in ("work", "full"):
            cmd = (directory / binary, str(layout), phase, path, "3")
            result = subprocess.run(cmd, text=True, capture_output=True, timeout=15)
            validate(result, expected, 3, binary.endswith("-counted"), phase)
            totals["refused" if expected is None else "accepted"] += 1
    print(binary, totals["accepted"], "accepted", totals["refused"], "refused")


def profiles(directory, binary):
    """Check all allocations for a smaller directory without the name index."""
    indirect = 8 if binary == "rust-counted" else 16
    name_bytes = 3 if binary == "rust-counted" else 4
    path = directory / "cost.bin"
    for peak, stride, steps in ((1, 1, 0), (1, 1, 9), (4, 2, 8), (8, 8, 1),
                                (16, 2, 2), (64, 1, 5), (128, 2, 4)):
        words = [1 if i % 2 == 0 else peak * 2 + 1 for i in range(steps)]
        encode(path, peak, stride, [f"{i:03d}" for i in range(2 * peak)], words)
        capacity = max(4, peak)
        active = peak // stride
        free = peak - active
        capacity_free = 0 if not free else max(4, 1 << (free - 1).bit_length())
        grows = steps and capacity_free == free
        new = max(4, 2 * capacity_free) if grows else capacity_free
        for layout in range(3):
            # Villanelle also keeps a trailing zero. Only occupied boxes own a tube.
            base = capacity * (32 + 8 + (indirect if layout == 2 else 160))
            payload = name_bytes + (160 if layout == 2 else 0)
            before = base + 8 * capacity_free + active * payload
            after = before + 8 * (new - capacity_free)
            change = steps * (2 if layout == 2 else 1) + bool(grows)
            size = steps * payload + (8 * new if grows else 0)
            command = (directory / binary, str(layout), "work", path, "3")
            fields = subprocess.check_output(command, text=True).strip().split(",")
            if peak == 128:
                assert float(fields[0]) > 0, fields
            costs = tuple(map(int, fields[1:4] + fields[-2:]))
            expected = (change, after - before, size, before, after)
            assert costs == expected, (layout, peak, stride, steps, costs, expected)
    print(binary, "21 allocation profiles")


def build(vn2, directory):
    program = HERE / "churn.rails"
    module, _ = v2_measure.declared(v2_measure.run(vn2, "emit-llvm", program).stdout)
    header = v2_measure.run(vn2, "emit-c", program).stdout
    (directory / "module.h").write_text(header)
    linker = ["-fuse-ld=lld"] if platform.system() == "Linux" else []
    for name, ir in [("villanelle", module), ("villanelle-counted", v2_measure.counted(module))]:
        (directory / "module.ll").write_text(ir)
        subprocess.run(["clang", "-O3", "-flto", "-c", "module.ll", "-o", "module.o"],
                       check=True, cwd=directory)
        subprocess.run(["clang", "-O3", "-flto", "-Wall", "-Wextra", "-Werror", *linker,
                        "-I.", "module.o", HERE / "churn.c", "-o", name], check=True, cwd=directory)
        check(directory, name)
    profiles(directory, "villanelle-counted")
    for name, flags in [("rust", []), ("rust-counted", ["--cfg", "allocation_counts"])]:
        subprocess.run(["rustc", "--edition=2021", "-D", "warnings", "-C", "opt-level=3",
                        *flags, HERE / "churn.rs", "-o", directory / name], check=True)
        check(directory, name)
    profiles(directory, "rust-counted")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(prefix="tube-check-") as work:
        build(Path(sys.argv[1]).resolve(), Path(work))
