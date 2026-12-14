"""Regenerate the per-workload ratios from the two link orders of each host.

Usage: summarize.py [DIRECTORY] > summary.csv   (reads DIRECTORY/*.csv.gz, raw by default;
totals go to stderr)
"""
from pathlib import Path
import csv
import gzip
import math
import statistics
import sys
from collections import defaultdict

root = Path(__file__).resolve().parent
names = ("current", "block_move", "published", "rust_original", "rust_matched", "rust_std")
ratios = (("current", "rust_matched"), ("block_move", "rust_matched"), ("published", "rust_original"),
          ("current", "block_move"), ("block_move", "published"), ("current", "published"),
          ("rust_matched", "rust_original"), ("current", "rust_std"))
out = csv.writer(sys.stdout, lineterminator="\n")
out.writerow(["sample", "n", "pattern", "descending", *(f"{a}_over_{b}" for a, b in ratios)])
files = sorted((root / (sys.argv[1] if len(sys.argv) > 1 else "raw")).glob("*.csv.gz"))
assert files and len(files) % 2 == 0, files
every = defaultdict(list)
for path in files:
    groups = defaultdict(dict)
    with gzip.open(path, "rt", newline="") as stream:
        for row in csv.DictReader(stream):
            cell = (int(row["n"]), row["pattern"], int(row["descending"]))
            method, turn = row["implementation"], int(row["round"])
            times = groups[(cell, method)]
            assert turn not in times and int(row["ns"]) > 0 and int(row["batch"]) > 0
            times[turn] = int(row["ns"]) / int(row["batch"])
    assert len(groups) == 108 * len(names)
    medians = {}
    for key, times in groups.items():
        assert set(times) == set(range(12))
        # Round 0 warms the program.
        medians[key] = statistics.median(times[i] for i in range(1, 12))
    cases = sorted(cell for cell, method in groups if method == "current")
    assert len(cases) == 108
    sample = path.name.removesuffix(".csv.gz")
    host = defaultdict(list)
    for cell in cases:
        values = [medians[cell, a] / medians[cell, b] for a, b in ratios]
        out.writerow([sample, *cell, *(f"{value:.6f}" for value in values)])
        for pair, value in zip(ratios, values):
            host[pair].append((value, cell))
            every[pair].append((value, sample, cell))
    for pair in ratios[:6]:
        worst = max(host[pair])
        print(f"{sample}: {pair[0]} / {pair[1]}: over 1.2 in "
              f"{sum(value > 1.2 for value, _ in host[pair])} of 108, worst {worst[0]:.3f} "
              f"at {worst[1]}", file=sys.stderr)
for pair in ratios:
    values = [value for value, _, _ in every[pair]]
    mean = math.exp(sum(math.log(value) for value in values) / len(values))
    worst = max(every[pair])
    print(f"all {len(values)}: {pair[0]} / {pair[1]}: geometric mean {mean:.3f}, over 1.2 in "
          f"{sum(value > 1.2 for value in values)}, worst {worst[0]:.3f} at {worst[1]} {worst[2]}",
          file=sys.stderr)
