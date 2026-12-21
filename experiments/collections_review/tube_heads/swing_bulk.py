"""Separate vector initialization from the two bulk copy operations.

The optimized code keeps a scalar append loop for vacant positions in
both builds. Identify a sentinel store followed by a length increment.
These workloads use an empty job pool. No job slots are initialized.
"""
from argparse import ArgumentParser
import csv
from pathlib import Path
import re
import subprocess
import tempfile

import bulk
import measure
from check import PROBE, change, instrument, validate
import swing


def probe():
    code = change(PROBE, "totals[4]", "totals[6]")
    code = change(code, "i < 4", "i < 6")
    code = change(code, "i == 3", "i == 5")
    return change(code, "kind > 2", "kind > 4")


def observe(module):
    lines = instrument(module).splitlines()
    out = []
    pushes = fills = 0
    for i, line in enumerate(lines):
        if line.startswith("  store i64 -1,"):
            add = re.match(r"  (%[\w.]+) = add (?:nuw |nsw )*i64 [^,]+, 1\b", lines[i + 1])
            if add and lines[i + 2].startswith(f"  store i64 {add[1]},"):
                out.append("  call void @event(i32 3, i64 8)")
                pushes += 1
        if re.search(r"\b(?:call|invoke)\s+[^@]*@(?:llvm\.)?memset", line):
            size, = re.findall(r"@llvm\.memset\.p0\.i64\(.+, i64 (%[\w.]+|\d+), i1 false\)", line)
            out.append(f"  call void @event(i32 4, i64 {size})")
            fills += 1
        out.append(line)
    assert pushes and fills
    return "\n".join(out) + "\n"


def read(path, size, last):
    with path.open() as stream:
        reader = csv.reader(stream)
        header = next(reader)
        assert header[size - 1] == "phase" and header[-1] == last
        samples = list(reader)
    assert all(len(row) == len(header) for row in samples)
    result = {tuple(row[:size]): tuple(map(int, row[size:])) for row in samples}
    assert len(result) == len(samples)
    return result


def check_fills(rows):
    # Compare identical sequences. The extra fixed-size fills on
    # a release path must scale with the number of rebuilds.
    cost = {}
    keep = {}
    for peak, high, mode, layout, lang, phase, positions, filled in rows:
        key = peak, high, mode, lang, phase
        if layout == "indexed":
            keep[key] = positions, filled
        elif layout in ("drop_one", "drop_two"):
            prior, baseline = keep[key]
            low, _, cycles = swing.plan(int(high), mode)
            if layout == "drop_one" and low == 2:
                assert (positions, filled) == (prior, baseline)
            else:
                assert positions - prior == 24 * int(peak) * cycles
                unit, remainder = divmod(filled - baseline, cycles)
                assert remainder == 0 and unit >= 0
                assert unit == cost.setdefault(lang, unit)
    assert set(cost) == {"villanelle", "rust"}
    return cost


def compare(directory, reference, output):
    writes = read(reference / "logical.csv", 5, "initial_position_bytes")
    copies = read(reference / "bulk.csv", 6, "memmove_bytes")
    rows = []
    for case in swing.CASES:
        script = swing.prepare(directory, *case)
        for phase in ("work", "full"):
            for layout, name in enumerate(swing.LAYOUTS):
                key = (*map(str, case), name)
                initial = writes.pop((*key, phase))[-1]
                for lang in ("villanelle", "rust"):
                    command = directory / lang, str(layout), phase, script.file, "1"
                    run = subprocess.run(command, capture_output=True, text=True, check=True)
                    counts, run.stderr = run.stderr.split("\n", 1)
                    validate(run, script.result, 1, False, phase)
                    *before, positions, filled = map(int, counts.split(","))
                    assert tuple(before) == copies.pop((*key, lang, phase))
                    assert positions == initial, (key, lang, phase, positions, initial)
                    assert filled >= 0
                    rows.append((*key, lang, phase, positions, filled))
    assert not writes and not copies
    print("extra fill bytes per rebuild", check_fills(rows))
    fields = ("peak_tubes", "live", "mode", "layout", "language", "phase",
              "vacant_bytes", "memset_bytes")
    measure.write(output, fields, rows)
    print(len(rows), "optimized initialization profiles")


if __name__ == "__main__":
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("vn2", type=Path)
    parser.add_argument("reference", type=Path, help="directory with the two swing tables")
    parser.add_argument("output", type=Path)
    parser.add_argument("--clang", default="clang")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="tube-init-") as work:
        bulk.build(Path(work), args.vn2.resolve(), args.clang, True, probe(), observe)
        compare(Path(work), args.reference, args.output)
