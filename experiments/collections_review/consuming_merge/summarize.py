"""Verify matched logical work and summarize order-balanced paired measurements."""
import csv
from collections import defaultdict
from pathlib import Path
from statistics import median

keys = ("n", "left", "pattern", "descending", "left_spare")
def key(row):
    return tuple(row[k] for k in keys)

with open("counts.csv") as f:
    work = defaultdict(dict)
    for row in csv.DictReader(f):
        work[key(row)][row["implementation"]] = row
assert len(work) == 193
for k, methods in work.items():
    rail, rust = methods["rails"], methods["rust"]
    for column in ("comparisons", "merge_rows", "join_rows"):
        assert rail[column] == rust[column], (k, column, rail, rust)
    n, left = map(int, k[:2])
    assert int(rail["join_rows"]) == (n - left if left else 0)
    if 0 < left < n:
        assert int(rail["merge_rows"]) > 0 and int(rail["comparisons"]) > 0
        assert int(rail["allocations"]) + int(rail["reallocations"]) > 0

with open("time.csv") as f:
    times = defaultdict(lambda: defaultdict(dict))
    for row in csv.DictReader(f):
        r = int(row["round"])
        if r >= 2:
            times[key(row)][row["implementation"]][r] = int(row["ns"]) / int(row["batch"])
assert times.keys() == work.keys()
with open("medians.csv", "w") as out:
    table = csv.writer(out)
    table.writerow((*keys, "rails_ns", "rust_ns", "paired_ratio"))
    for k, methods in times.items():
        rails, rust = methods["rails"], methods["rust"]
        assert rails.keys() == rust.keys() == set(range(2, 10))
        ratios = [rails[r] / rust[r] for r in rails]
        # Four samples in each execution order, after both warm-up rounds.
        table.writerow((*k, median(rails.values()), median(rust.values()), median(ratios)))
print(f"{len(work)} cases with both public ownership paths and matching logical writes")
