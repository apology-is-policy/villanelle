"""Check one host's results: complete timings, and work equal to the matched Rust.

Usage: check.py DIRECTORY
"""
import csv
import sys
from collections import Counter, defaultdict
from pathlib import Path

out = Path(sys.argv[1])
names = ("current", "block_move", "published", "rust_original", "rust_matched", "rust_std")
for order in ("current_first", "published_first", "current_first-default", "published_first-default"):
    rows = list(csv.DictReader(open(out / f"{order}.csv")))
    cells = Counter((r["n"], r["pattern"], r["descending"], r["implementation"]) for r in rows)
    assert len(cells) == 108 * len(names) and set(cells.values()) == {12}, order
    assert all(int(r["ns"]) > 0 and int(r["batch"]) > 0 for r in rows)
    # Round 0 touches the memory; the count is of the rounds that are measured.
    faulting = sum(int(r["minor_faults"]) > 0 for r in rows if int(r["round"]) > 0)
    print(order, len(rows), "timings", len(cells), "workload and implementation pairs;",
          faulting, "measured timings with a page fault")

# The counted build: each Villanelle sort does the work of its Rust reference,
# and the compiler alone changes none of it.
groups = defaultdict(dict)
for row in csv.DictReader(open(out / "counts.csv")):
    groups[int(row["n"]), row["pattern"], int(row["descending"])][row["implementation"]] = row
assert len(groups) == 11 * 6 * 2
matched = ("comparisons", "rows_written", "scratch_rows", "stack_peak", "pushes", "pops",
           "allocations", "requested_bytes", "peak_live_bytes", "frees")
fewer = same = 0
for case, group in sorted(groups.items()):
    assert set(group) == set(names), case
    for ours, other in (("current", "rust_matched"), ("block_move", "current"),
                        ("published", "rust_original")):
        for field in matched:
            assert group[ours][field] == group[other][field], (case, ours, field)
    for field in matched:
        if field != "rows_written":
            assert group["block_move"][field] == group["published"][field], (case, field)
    now, before = (int(group[name]["rows_written"]) for name in ("block_move", "published"))
    assert now <= before, case
    fewer += now < before
    same += now == before
print("counts:", len(groups), "workloads; comparisons, allocations and the pending stack equal;",
      "rows written by the block move fewer in", fewer, "and equal in", same)
