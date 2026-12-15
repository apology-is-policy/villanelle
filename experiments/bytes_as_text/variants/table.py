"""The ratios of `results/variants.csv` as tables: for each session, machine
and compiler, the time of compiled Villanelle over the time of Rust for each
variant and case, as the least and the greatest of the session's rounds.

Usage (from the repository root):
    python3 -B experiments/bytes_as_text/variants/table.py [SESSION]
"""
import csv
import math
from pathlib import Path
import sys

HERE = Path(__file__).resolve().parent
ORDER = ("first", "ranges", "branches", "wide", "wide2", "wide3", "long3")


def main():
    wanted = sys.argv[1] if len(sys.argv) > 1 else None
    groups = {}
    with (HERE.parent / "results" / "variants.csv").open() as source:
        for row in csv.DictReader(source):
            key = (row["session"], row["machine"], row["compiler"])
            ratios = groups.setdefault(key, {}).setdefault(row["variant"], {})
            ratios.setdefault(row["case"], []).append(float(row["ratio"]))
    for (session, machine, compiler), variants in groups.items():
        if wanted and session != wanted:
            continue
        names = [name for name in ORDER if name in variants]
        cases = list(variants[names[0]])
        rounds = len(variants[names[0]][cases[0]])
        print(f"\n{session}: {machine}, {compiler}, {rounds} rounds\n")
        print("| Case | " + " | ".join(f"`{name}`" for name in names) + " |")
        print("| --- |" + " ---: |" * len(names))
        for case in cases:
            cells = []
            for name in names:
                low, high = min(variants[name][case]), max(variants[name][case])
                cells.append(f"{low:.2f}" if f"{low:.2f}" == f"{high:.2f}" else f"{low:.2f}–{high:.2f}")
            pattern, size = case.split()
            print(f"| `{pattern}` {int(size):,} | " + " | ".join(cells) + " |")
        means, worst = [], []
        for name in names:
            per_round = [[variants[name][case][r] for case in cases]
                         for r in range(len(variants[name][cases[0]]))]
            means.append(" to ".join(sorted({f"{math.exp(sum(map(math.log, r)) / len(r)):.2f}"
                                             for r in per_round})))
            worst.append(f"{max(max(r) for r in per_round):.2f}")
        print("| Geometric mean | " + " | ".join(means) + " |")
        print("| Worst | " + " | ".join(worst) + " |")


main()
