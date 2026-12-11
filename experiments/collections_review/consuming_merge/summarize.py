"""Verify matched logical work and summarize order-balanced paired measurements."""
import csv
from collections import defaultdict
from math import sqrt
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
    table = csv.writer(out, lineterminator="\n")
    table.writerow((*keys, "rails_ns", "rust_ns", "rails_first_ratio", "rust_first_ratio",
                    "pooled_pair_median", "order_balanced_ratio"))
    for k, methods in times.items():
        rails, rust = methods["rails"], methods["rust"]
        assert rails.keys() == rust.keys() == set(range(2, 10))
        ratios = [rails[r] / rust[r] for r in range(2, 10)]
        # Multiplicative first/second effects invert when the order flips.
        # Keep each order visible and weight their log ratios equally.
        rails_first = median(ratios[::2])
        rust_first = median(ratios[1::2])
        table.writerow((*k, median(rails.values()), median(rust.values()), rails_first,
                        rust_first, median(ratios), sqrt(rails_first * rust_first)))
print(f"{len(work)} cases with both public ownership paths and matching logical writes")
