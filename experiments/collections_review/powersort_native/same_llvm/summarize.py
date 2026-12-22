"""One host's times by variant and place. Usage: summarize.py DIRECTORY"""
import csv, math, statistics as st, sys
from collections import defaultdict
from pathlib import Path
out = Path(sys.argv[1]); shifts = ("0", "16", "32", "48")
SLOTS = {"current": "clang", "block_move": "same LLVM", "published": "same LLVM, no wish", "rust_matched": "rust"}
T = defaultdict(lambda: defaultdict(list))
for s in shifts:
    for r in csv.DictReader(open(out / f"{s}.csv")):
        if int(r["round"]) and r["implementation"] in SLOTS:
            T[int(r["n"]), r["pattern"], int(r["descending"])][SLOTS[r["implementation"]], s].append(int(r["ns"]) / int(r["batch"]))
mean = lambda v: math.exp(sum(map(math.log, v)) / len(v))
assert len(T) == 108
M = {c: {k: st.median(v) for k, v in t.items() if len(v) == 11} for c, t in T.items()}
assert all(len(m) == 16 for m in M.values())
print("ratio to the mean of Rust's four places: geometric mean, how many of 108 over 1.2, worst")
print("| variant | " + " | ".join(f"shift {s}" for s in shifts) + " | worst place |")
for v in SLOTS.values():
    base = {c: mean([m["rust", s] for s in shifts]) for c, m in M.items()}
    cell = lambda x: f"{mean(x):.3f} {sum(i > 1.2 for i in x)} {max(x):.3f}"
    print(f"| {v} | " + " | ".join(cell([M[c][v, s] / base[c] for c in M]) for s in shifts) + " | "
          + cell([max(M[c][v, s] for s in shifts) / base[c] for c in M]) + " |")
print("slowest place over fastest, the five largest of each variant")
for v in SLOTS.values():
    w = sorted(((max(m[v, s] for s in shifts) / min(m[v, s] for s in shifts), c) for c, m in M.items()), reverse=True)[:5]
    print(f"  {v:18}", "; ".join(f"{x:.2f} {c[0]} {c[1]} {'desc' if c[2] else 'asc'}" for x, c in w))
with open(out / "medians.csv", "w", newline="") as f:
    w = csv.writer(f, lineterminator="\n"); w.writerow(["n", "pattern", "descending", "variant", "shift", "ns"])
    for c, m in sorted(M.items()):
        for (v, s), x in sorted(m.items()): w.writerow([*c, v, s, f"{x:.1f}"])
