"""Report medians for the three head selectors. Every workload has equal weight."""
import csv
from math import isfinite
from pathlib import Path
from statistics import geometric_mean
import sys

import measure as study


def read(path, cases):
    with path.open() as stream:
        rows = list(csv.DictReader(stream))
    assert [(int(r["peak_tubes"]), int(r["live"]), r["mode"]) for r in rows] == cases
    return rows


def allocations(folder, cases):
    data = read(folder / "costs.csv", [case for case in cases for _ in study.LAYOUTS])
    assert [r["layout"] for r in data] == list(study.LAYOUTS) * len(cases)
    for case, scan, saved, indexed in zip(cases, data[::3], data[1::3], data[2::3], strict=True):
        for lang in study.LANGUAGES:
            group = []
            for row in (scan, saved, indexed):
                fields = ("calls", "peak_extra", "requested", "before", "after")
                cost = tuple(int(row[f"{lang}_work_{k}"]) for k in fields)
                full = tuple(int(row[f"{lang}_full_{k}"]) for k in fields[:3])
                assert min(cost) >= 0 and min(full) > 0
                assert cost[2] >= cost[1] >= cost[4] - cost[3]
                assert full[0] > cost[0] and full[2] > cost[2]
                assert full[2] >= full[1] >= cost[3] + cost[1]
                group.append(cost)
            study.check_costs(case, lang, *group)
    return data


def summaries(rows, phase, layouts=study.LAYOUTS):
    wins = [0] * len(layouts)
    ties = 0
    rel = [[] for _ in layouts]
    rust = [[] for _ in layouts]
    for row in rows:
        native = [float(row[f"{k}_villanelle_{phase}_ns"]) for k in layouts]
        reference = [float(row[f"{k}_rust_{phase}_ns"]) for k in layouts]
        assert all(isfinite(x) and x > 0 for x in native + reference)
        if native.count(min(native)) == 1:
            wins[native.index(min(native))] += 1
        else:
            ties += 1
        for i in range(len(layouts)):
            rel[i].append(native[i] / native[0])
            rust[i].append(native[i] / reference[i])
    return wins, ties, [geometric_mean(x) for x in rel], [geometric_mean(x) for x in rust]


def summary(label, data, phase, layouts=study.LAYOUTS):
    wins, ties, base, rust = summaries(data, phase, layouts)
    ratios = lambda xs: "/".join(f"{x:.4f}" for x in xs)
    print(label, phase, "wins", *wins, "ties", ties,
          "relative to scan", ratios(base), "relative to Rust", ratios(rust))


def report(folder):
    for name, cases in [("primary", study.CASES), ("small", study.SMALL)]:
        path = folder / "small" if name == "small" else folder
        costs = allocations(path, cases)
        print(name, len(costs), "allocation rows checked")
        for run in (1, 2):
            data = read(path / f"times-{run}.csv", cases)
            for phase in ("work", "full"):
                summary(f"{name} run {run}", data, phase)
            if name == "small":
                for n in sorted({peak for peak, live, _ in cases if peak == live}):
                    subset = [r for r in data if r["peak_tubes"] == r["live"] == str(n)]
                    summary(f"{n} steady", subset, "work")
                subset = [r for r in data if r["peak_tubes"] != r["live"]]
                summary("after burst", subset, "work")
            else:
                for mode in study.MODES:
                    summary(mode, [r for r in data if r["mode"] == mode], "work")


if __name__ == "__main__":
    report(Path(sys.argv[1]) if len(sys.argv) > 1 else Path(__file__).parent / "results")
