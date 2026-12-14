"""Relate the time of a measured round to the page faults taken inside it.

Usage: faults.py DIRECTORY   (reads DIRECTORY/*.csv.gz)
For each file: how many measured timings took a page fault, and, over the
workload and implementation pairs that have rounds of both kinds, the time of
the rounds with faults over the time of the rounds without.
"""
from pathlib import Path
import csv
import gzip
import math
import statistics
import sys
from collections import defaultdict

root = Path(__file__).resolve().parent
files = sorted((root / sys.argv[1]).glob("*.csv.gz"))
assert files, sys.argv[1]
for path in files:
    groups = defaultdict(list)
    with gzip.open(path, "rt", newline="") as stream:
        for row in csv.DictReader(stream):
            if int(row["round"]) > 0:
                key = (int(row["n"]), row["pattern"], int(row["descending"]), row["implementation"])
                batch = int(row["batch"])
                groups[key].append((int(row["minor_faults"]) / batch, int(row["ns"]) / batch))
    timings = sum(len(rounds) for rounds in groups.values())
    faulting = sum(faults > 0 for rounds in groups.values() for faults, _ in rounds)
    ratios, extra, per_fault = [], [], []
    for rounds in groups.values():
        hit = [(faults, time) for faults, time in rounds if faults > 0]
        clean = [time for faults, time in rounds if faults == 0]
        if hit and clean:
            slow, fast = statistics.median(time for _, time in hit), statistics.median(clean)
            ratios.append(slow / fast)
            extra.append(slow - fast)
            per_fault.append((slow - fast) / statistics.median(faults for faults, _ in hit))
    line = f"{path.name.removesuffix('.csv.gz')}: {faulting} of {timings} measured timings took a page fault"
    if ratios:
        mean = math.exp(sum(math.log(value) for value in ratios) / len(ratios))
        line += (f"; in {len(ratios)} pairs with rounds of both kinds the rounds with faults took "
                 f"{mean:.3f} of the others (geometric mean), {statistics.median(extra):.0f} ns more "
                 f"at the median, {statistics.median(per_fault):.0f} ns for each fault")
    print(line)
