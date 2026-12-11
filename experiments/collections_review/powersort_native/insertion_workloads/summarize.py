"""Regenerate the per-workload ratios from the two link orders of each host."""
from pathlib import Path
import csv
import gzip
import statistics
import sys
from collections import defaultdict

root = Path(__file__).resolve().parent
out = csv.writer(sys.stdout, lineterminator="\n")
out.writerow(["sample", "n", "pattern", "descending", "source_over_original_rust",
              "block_over_block_rust", "directed_over_block_rust", "directed_over_source"])
files = sorted((root / "raw").glob("*.csv.gz"))
assert len(files) == 6
for path in files:
    groups = defaultdict(dict)
    with gzip.open(path, "rt", newline="") as stream:
        for row in csv.DictReader(stream):
            cell = (int(row["n"]), row["pattern"], int(row["descending"]))
            method, turn = row["implementation"], int(row["round"])
            times = groups[(cell, method)]
            assert turn not in times and int(row["ns"]) > 0 and int(row["batch"]) > 0
            times[turn] = int(row["ns"]) / int(row["batch"])
    assert len(groups) == 108 * 6
    medians = {}
    for key, times in groups.items():
        assert set(times) == set(range(12))
        medians[key] = statistics.median(times[i] for i in range(1, 12))
    cases = sorted(cell for cell, method in groups if method == "normal")
    assert len(cases) == 108
    for cell in cases:
        def ratio(left, right):
            return f"{medians[cell, left] / medians[cell, right]:.6f}"
        out.writerow([path.name.removesuffix(".csv.gz"), *cell,
                      ratio("normal", "rust_original"), ratio("plain_block", "rust_matched"),
                      ratio("directed_block", "rust_matched"), ratio("directed_block", "normal")])
