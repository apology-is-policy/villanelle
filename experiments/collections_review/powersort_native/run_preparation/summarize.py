"""Regenerate each elapsed-time summary from the raw trials kept beside this file."""
from collections import defaultdict
import csv
import gzip
import hashlib
from pathlib import Path
from statistics import geometric_mean, median
import sys

directory = Path(__file__).parent
for line in (directory / "raw-sha256.txt").read_text().splitlines():
    expected, relative = line.split()
    data = gzip.decompress((directory / relative).read_bytes())
    assert hashlib.sha256(data).hexdigest() == expected, relative

records = list(csv.DictReader((directory / "series.csv").open()))
summary = csv.writer(sys.stdout, lineterminator="\n")
summary.writerow(("series", "implementation", "reference", "within_1_2", "cases", "geometric_mean", "worst", "size", "shape", "descending"))
for entry in records:
    trials = defaultdict(lambda: defaultdict(list))
    with gzip.open(directory / entry["raw"], "rt") as source:
        for row in csv.DictReader(source):
            if int(row["round"]) == 0:
                continue
            key = (int(row["n"]), row["pattern"], int(row["descending"]))
            elapsed = int(row["ns"]) / int(row["batch"])
            trials[key][row["implementation"]].append(elapsed)
    assert len(trials) == 108
    assert all(len(samples) == 11 for case in trials.values() for samples in case.values())
    by_case = {k: {m:median(samples) for m,samples in methods.items()} for k,methods in trials.items()}
    for impl in entry["methods"].split():
        for ref in entry["references"].split():
            if impl == ref:
                continue
            ratios = [(times[impl] / times[ref], key) for key,times in by_case.items()]
            highest, key = max(ratios)
            summary.writerow((entry["series"], impl, ref, sum(r <= 1.2 for r,_ in ratios), len(ratios), f"{geometric_mean(r for r,_ in ratios):.3f}", f"{highest:.3f}", *key))
