"""Verify retained samples, measured work, and the per-workload timing summary."""
from collections import defaultdict
import csv
import gzip
import hashlib
from pathlib import Path
from statistics import geometric_mean, median
import sys

directory = Path(__file__).parent
writer = csv.writer(sys.stdout, lineterminator="\n")
writer.writerow(("series", "implementation", "reference", "within_1_2", "cases",
                 "geometric_mean", "worst", "size", "shape", "descending"))
for entry in csv.DictReader((directory / "series.csv").open()):
    data = gzip.decompress((directory / entry["raw"]).read_bytes())
    assert hashlib.sha256(data).hexdigest() == entry["sha256"], entry["raw"]
    rows = list(csv.DictReader(data.decode().splitlines()))
    kind = entry["kind"]
    if kind == "counts":
        work = defaultdict(dict)
        for row in rows:
            name = row.pop("implementation")
            del row["ns"]
            key = (row["n"], row["pattern"], row["descending"])
            work[key][name] = row
        assert len(work) == 132
        assert all(w["rails"] == w["rust_powersort"] for w in work.values())
        continue
    if kind == "sanitizer":
        assert {int(r["n"]) for r in rows} == {0, 1, 31, 32, 33, 63, 64, 65, 257}
        assert len(rows) == 108 * 3 and {r["implementation"] for r in rows} == {
            "rails", "rust_powersort", "rust_std"}
        continue
    measurements = defaultdict(lambda: defaultdict(list))
    for row in rows:
        if kind == "sort":
            if int(row["round"]) == 0:
                continue
            key = (int(row["n"]), row["pattern"], int(row["descending"]))
            elapsed = int(row["ns"]) / int(row["batch"])
        else:
            assert kind == "exchange"
            assert all(int(row[c]) == 0 for c in ("allocations", "requested_bytes", "frees"))
            key = (int(row["rows"]), row["pattern"], "")
            elapsed = int(row["elapsed_ns"]) / int(row["calls"])
        measurements[key][row["implementation"]].append(elapsed)
    rounds, cases = (11, 108) if kind == "sort" else (24, 15)
    assert len(measurements) == cases
    assert all(len(trials) == rounds for values in measurements.values() for trials in values.values())
    medians = {k: {name: median(samples) for name, samples in values.items()}
               for k, values in measurements.items()}
    for impl in ("current", "previous"):
        refs = ("previous", "rust_original", "rust_std") if kind == "sort" else ("previous", "rust")
        for ref in refs:
            if impl == ref:
                continue
            ratios = [(values[impl] / values[ref], key) for key, values in medians.items()]
            highest, worst_case = max(ratios)
            writer.writerow((entry["series"], impl, ref, sum(r <= 1.2 for r, _ in ratios),
                             len(ratios), f"{geometric_mean(r for r, _ in ratios):.3f}",
                             f"{highest:.3f}", *worst_case))
