"""The table of the counted B+tree in the README: medians of the paired rounds
under `results/v2/b-plus-tree`, which hold, for each round, each build (`array`,
the sorted array of 6c1084e; `bisect` and `linear`, the counted B+tree searched
by halves or from the first key) and each key type (`string`, `u32`), the
results of `measure.py` or `measure_u32.py`.

A Villanelle time is the median of the four measured beside the two
baselines in the two rounds; a Rust time the median of the six measured
beside the three builds in the two rounds. Writes `medians.csv` beside the
rounds and prints the table.

Usage (from the repository root):
    python3 -B experiments/ordered_maps/v2/tabulate.py
"""
import csv
from collections import defaultdict
from pathlib import Path
import statistics

HERE = Path(__file__).resolve().parent
RESULTS = HERE.parent / "results" / "v2" / "b-plus-tree"
BUILDS = ("array", "bisect", "linear")
OPERATIONS = ("insert", "lookup", "scan", "drain")


def main():
    villanelle = defaultdict(list)
    rust = defaultdict(list)
    for summary in sorted(RESULTS.glob("r*/*/*/summary.csv")):
        key, build = summary.parent.name, summary.parent.parent.name
        with summary.open() as file:
            for row in csv.DictReader(file):
                operation, n, baseline = row["case"].split()
                villanelle[(key, operation, int(n), build)].append(float(row["villanelle_ns"]))
                rust[(key, operation, int(n), baseline)].append(float(row["rust_ns"]))
    cases = sorted({(key, operation, n) for key, operation, n, _ in villanelle},
                   key=lambda case: (case[0], OPERATIONS.index(case[1]), case[2]))
    rows = []
    for key, operation, n in cases:
        times = [statistics.median(villanelle[(key, operation, n, build)]) for build in BUILDS]
        flat = statistics.median(rust[(key, operation, n, "flat")])
        btree = statistics.median(rust[(key, operation, n, "btree")])
        rows.append((key, operation, n, *times, flat, btree))
    with (RESULTS / "medians.csv").open("w", newline="") as file:
        writer = csv.writer(file)
        writer.writerow(["key", "operation", "entries", "array_ns", "tree_bisection_ns",
                         "tree_linear_ns", "rust_flat_ns", "rust_btree_ns"])
        for row in rows:
            writer.writerow([*row[:3], *(f"{time:.1f}" for time in row[3:])])
    print("| Keys | Workload | Entries | Array ns | Tree, linear ns | Tree, bisection ns "
          "| Linear / bisection | Linear / array | Linear / `BTreeMap` |")
    print("| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |")
    for key, operation, n, array, bisect, linear, flat, btree in rows:
        print(f"| {key} | {operation} | {n:,} | {array:,.0f} | {linear:,.0f} | {bisect:,.0f} "
              f"| {linear / bisect:.2f} | {linear / array:.2f} | {linear / btree:.2f} |")


main()
