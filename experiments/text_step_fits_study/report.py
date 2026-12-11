import csv
import statistics
import sys
from collections import defaultdict
from pathlib import Path

for file in sys.argv[1:]:
    rows = defaultdict(lambda: defaultdict(list))
    for row in csv.reader(Path(file).read_text().splitlines()):
        if row[0] == "timing":
            _, name, _, method, ns, reps, scalars = row
            rows[name][method].append(int(ns) / (int(reps) * int(scalars)))
    print("path,input,before_ns,after_ns,rust_ns,after_over_before,before_over_rust,after_over_rust")
    for name, methods in rows.items():
        assert all(len(times) == 18 for times in methods.values())
        b, a, r = (statistics.median(methods[m]) for m in ("before", "after", "rust"))
        print(f"{Path(file).name},{name},{b:.6f},{a:.6f},{r:.6f},{a/b:.4f},{b/r:.4f},{a/r:.4f}")
