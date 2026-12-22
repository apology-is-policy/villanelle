"""Ratios of the three compilers and Rust's sort to the matched Rust sort, from raw/*.csv.gz.

Usage: summarize.py > summary.csv   (tables go to stderr)
"""
from collections import defaultdict
from pathlib import Path
import csv
import gzip
import math
import statistics
import sys

# The names of the slots in the raw files, and what they held in this run.
SLOTS = {"published": "before", "block_move": "rule", "current": "all_borrows"}
root = Path(__file__).resolve().parent
out = csv.writer(sys.stdout, lineterminator="\n")
out.writerow(["sample", "n", "pattern", "descending"]
             + [f"{name}_over_rust" for name in SLOTS.values()] + ["rule_over_before", "rule_over_std"])
files = sorted((root / "raw").glob("*.csv.gz"))
assert len(files) == 12, files
total = defaultdict(list)


def mean(values):
    return math.exp(sum(map(math.log, values)) / len(values))


print("| Sample and link order | before | over 1.2 | worst | rule | over 1.2 | worst "
      "| all borrows | over 1.2 | worst |", file=sys.stderr)
for path in files:
    times = defaultdict(dict)
    with gzip.open(path, "rt", newline="") as stream:
        for row in csv.DictReader(stream):
            cell = (int(row["n"]), row["pattern"], int(row["descending"]))
            times[cell, row["implementation"]][int(row["round"])] = int(row["ns"]) / int(row["batch"])
    # Round 0 warms the program.
    median = {}
    for key, rounds in times.items():
        assert set(rounds) == set(range(12))
        median[key] = statistics.median(rounds[i] for i in range(1, 12))
    cells = sorted({cell for cell, _ in median})
    assert len(cells) == 108
    sample, here = path.name.removesuffix(".csv.gz"), defaultdict(list)
    for cell in cells:
        ratios = [median[cell, slot] / median[cell, "rust_matched"] for slot in SLOTS]
        others = [median[cell, "block_move"] / median[cell, name] for name in ("published", "rust_std")]
        out.writerow([sample, *cell, *(f"{value:.6f}" for value in ratios + others)])
        for slot, value in zip(SLOTS, ratios):
            here[slot].append(value)
            total[slot].append(value)
    line = [f"{mean(v):.3f} | {sum(x > 1.2 for x in v)} | {max(v):.3f}" for v in here.values()]
    print(f"| {sample} | " + " | ".join(line) + " |", file=sys.stderr)
line = [f"{mean(v):.3f} | {sum(x > 1.2 for x in v)} | {max(v):.3f}" for v in total.values()]
print(f"| All {len(total['current'])} | " + " | ".join(line) + " |", file=sys.stderr)
