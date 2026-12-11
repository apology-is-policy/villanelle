import csv
import statistics
from collections import defaultdict

groups = defaultdict(lambda: defaultdict(list))
with open("timings.csv") as inp:
    for row in csv.DictReader(inp):
        key = (int(row["length"]), row["needles"], row["query"])
        groups[key][row["implementation"]].append(int(row["elapsed_ns"]) / int(row["calls"]))
methods = list(next(iter(groups.values())))
print("length,needles,query", *(m + "_ns" for m in methods), *(m + "_over_rust" for m in methods if m != "rust"), sep=",")
for key, data in groups.items():
    medians = {m: statistics.median(data[m]) for m in methods}
    ratios = [medians[m]/medians["rust"] for m in methods if m != "rust"]
    print(*key, *(f"{medians[m]:.3f}" for m in methods), *(f"{r:.3f}" for r in ratios), sep=",")
