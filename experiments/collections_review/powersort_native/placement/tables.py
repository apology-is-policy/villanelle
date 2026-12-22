"""The tables of README.md from the medians of each host, raw/*.csv.gz, arm/*.csv.gz or nodes/*.csv.gz. Usage: tables.py [arm | nodes]"""
import csv, gzip, math, sys
from collections import defaultdict
from pathlib import Path
here = Path(__file__).parent; data = (sys.argv[1:] or ["raw"])[0]
SHIFTS = ("0", "16", "32", "48"); NAMES = ("plain", "loops 32", "flag 32" if data == "nodes" else "loops 64", "rust")
# In the study of the nodes the machines of one image and one processor family are a group.
group = lambda host: f"All {host[:-2]}" if data == "nodes" else "All"
mean = lambda v: math.exp(sum(map(math.log, v)) / len(v))
total = defaultdict(lambda: defaultdict(list))
print("| Host | " + " | ".join(f"{n} | over 1.2 | worst" for n in NAMES) + " |\n| --- |" + " ---: |" * 12)
spread = []
for path in sorted((here / data).glob("*.csv.gz")):
    M = defaultdict(dict)
    for r in csv.DictReader(gzip.open(path, "rt")):
        M[int(r["n"]), r["pattern"], int(r["descending"])][r["variant"], r["shift"]] = float(r["ns"])
    assert len(M) == 108 and all(len(m) == 16 for m in M.values()), path
    base = {c: mean([m["rust", s] for s in SHIFTS]) for c, m in M.items()}; cells = []; wide = []
    for n in NAMES:
        x = [max(m[n, s] for s in SHIFTS) / base[c] for c, m in M.items()]; total[group(path.name[:-7])][n] += x
        cells.append(f"{mean(x):.3f} | {sum(i > 1.2 for i in x)} | {max(x):.3f}")
        y = sorted(max(m[n, s] for s in SHIFTS) / min(m[n, s] for s in SHIFTS) for m in M.values()); wide.append(f"{mean(y):.3f} | {y[-1]:.2f}")
    print(f"| {path.name[:-7]} | " + " | ".join(cells) + " |"); spread.append((path.name[:-7], wide))
for name, x in total.items():
    print(f"| {name} | " + " | ".join(f"{mean(x[n]):.3f} | {sum(i > 1.2 for i in x[n])} | {max(x[n]):.3f}" for n in NAMES) + " |")
print()
print("| Host | " + " | ".join(f"{n} | widest" for n in NAMES) + " |\n| --- |" + " ---: |" * 8)
for name, wide in spread: print(f"| {name} | " + " | ".join(wide) + " |")
