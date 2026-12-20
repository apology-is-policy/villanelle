"""Show the paired ratios for the tube records. Each workload has equal weight."""
import csv
from pathlib import Path
from statistics import geometric_mean
import sys

import churn_measure as study


def read(path):
    with path.open() as stream:
        return list(csv.DictReader(stream))


def check(rows, cases):
    assert [(int(row["peak_tubes"]), int(row["live"]), row["mode"]) for row in rows] == cases


def report(results):
    costs = read(results / "costs.csv")
    check(costs, [case for case in study.CASES for _ in study.LAYOUTS])
    assert [row["layout"] for row in costs] == list(study.LAYOUTS) * len(study.CASES)
    for both, split, boxed in zip(costs[::3], costs[1::3], costs[2::3]):
        for key in ("before", "after", "requested", "calls", "peak_extra"):
            field = "villanelle_work_" + key
            assert both[field] == split[field]
        if both["peak_tubes"] == both["live"] == "64" and both["mode"] == "mixed":
            for row in (both, split, boxed):
                print("64 mixed", row["layout"], row["villanelle_work_calls"], "calls",
                      row["villanelle_work_requested"], "bytes")
        if (both["peak_tubes"], both["live"], both["mode"]) == ("4096", "64", "mixed"):
            for row in (both, split, boxed):
                print("4096 to 64", row["layout"], row["villanelle_work_before"], "bytes live")
    for run in (1, 2):
        data = read(results / f"times-{run}.csv")
        check(data, study.CASES)
        for phase in ("work", "full"):
            def times(layout, lang):
                values = [float(row[f"{layout}_{lang}_{phase}_ns"]) for row in data]
                assert all(0 < value < float("inf") for value in values)
                return values

            def ratios(left, right):
                return [a / b for a, b in zip(left, right, strict=True)]

            base = times("combined", "villanelle")
            for layout in study.LAYOUTS:
                values = times(layout, "villanelle")
                against = ratios(values, times(layout, "rust"))
                fastest = sum(v <= r for v, r in zip(values, times(layout, "rust"), strict=True))
                worst = study.CASES[against.index(max(against))]
                print(run, phase, layout, "vs combined", f"{geometric_mean(ratios(values, base)):.4f}",
                      "vs Rust", f"{geometric_mean(against):.4f}", "no slower", fastest,
                      "largest ratio", worst, f"{max(against):.4f}")


if __name__ == "__main__":
    report(Path(sys.argv[1]) if len(sys.argv) > 1 else Path(__file__).parent / "results")
