"""Summarize early/ordinary times and retain the balanced slot and predecessor strata."""
import collections
import csv
from pathlib import Path
import statistics
import sys


def contrasts(paths):
    out = csv.writer(sys.stdout, lineterminator="\n")
    out.writerow(("runner", "layout", "mode", "pattern", "descending", "schedule", "early_ns", "ordinary_ns", "ratio", "strata_geomean", "strata_wins", "strata_min", "strata_max"))
    for path in sorted(map(Path, paths)):
        grouped = collections.defaultdict(lambda: collections.defaultdict(list))
        strata = collections.defaultdict(lambda: collections.defaultdict(list))
        with path.open() as source:
            for row in csv.DictReader(source):
                method = row["method"]
                if method not in ("early", "ordinary"):
                    continue
                group = tuple(row[k] for k in ("mode", "pattern", "descending", "schedule"))
                ns = int(row["ns"])/int(row["batch"]) if "batch" in row else int(row["ns"])
                grouped[group][method].append(ns)
                if row["schedule"] == "2":
                    # Each pair controls the same previous method, ring position
                    # and number of trials, independent of the subject method.
                    key = (int(row["slot"]) % 6, row["predecessor"])
                    strata[group][(method, key)].append(ns)
        for group, times in sorted(grouped.items()):
            early = statistics.median(times["early"])
            ordinary = statistics.median(times["ordinary"])
            summary = [path.parent.name, path.stem[-1], *group, early, ordinary, f"{early/ordinary:.5f}"]
            if group[-1] == "2":
                cells = strata[group]
                keys = {key for m, key in cells if m == "ordinary"}
                assert len(keys) == 36 and all(len(v) == 3 for v in cells.values())
                ratios = [statistics.median(cells["early", k])/statistics.median(cells["ordinary", k]) for k in keys]
                summary.extend((f"{statistics.geometric_mean(ratios):.5f}", sum(r < 1 for r in ratios), f"{min(ratios):.5f}", f"{max(ratios):.5f}"))
            else:
                summary.extend(("", "", "", ""))
            out.writerow(summary)


if __name__ == "__main__":
    contrasts(sys.argv[1:])
