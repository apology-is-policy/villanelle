"""The tables of README.md from the medians of each host, raw/*.csv.gz or arm/*.csv.gz. Usage: tables.py [arm]"""
import csv, gzip, math, sys
from collections import defaultdict
from pathlib import Path
here = Path(__file__).parent; SHIFTS = ("0", "16", "32", "48"); NAMES = ("plain", "loops 32", "loops 64", "rust")
mean = lambda v: math.exp(sum(map(math.log, v)) / len(v))
total = defaultdict(list)
print("| Host | " + " | ".join(f"{n} | over 1.2 | worst" for n in NAMES) + " |\n| --- |" + " ---: |" * 12)
spread = []
for path in sorted((here / (sys.argv[1:] or ["raw"])[0]).glob("*.csv.gz")):
    M = defaultdict(dict)
    for r in csv.DictReader(gzip.open(path, "rt")):
        M[int(r["n"]), r["pattern"], int(r["descending"])][r["variant"], r["shift"]] = float(r["ns"])
    assert len(M) == 108 and all(len(m) == 16 for m in M.values()), path
    base = {c: mean([m["rust", s] for s in SHIFTS]) for c, m in M.items()}; cells = []; wide = []
    for n in NAMES:
        x = [max(m[n, s] for s in SHIFTS) / base[c] for c, m in M.items()]; total[n] += x
        cells.append(f"{mean(x):.3f} | {sum(i > 1.2 for i in x)} | {max(x):.3f}")
        y = sorted(max(m[n, s] for s in SHIFTS) / min(m[n, s] for s in SHIFTS) for m in M.values()); wide.append(f"{mean(y):.3f} | {y[-1]:.2f}")
    print(f"| {path.name[:-7]} | " + " | ".join(cells) + " |"); spread.append((path.name[:-7], wide))
print("| All | " + " | ".join(f"{mean(total[n]):.3f} | {sum(i > 1.2 for i in total[n])} | {max(total[n]):.3f}" for n in NAMES) + " |\n")
print("| Host | " + " | ".join(f"{n} | widest" for n in NAMES) + " |\n| --- |" + " ---: |" * 8)
for name, wide in spread: print(f"| {name} | " + " | ".join(wide) + " |")
