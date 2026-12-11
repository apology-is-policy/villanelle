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
            rows[name][method].append(int(ns)/(int(reps) * int(scalars)))
    print("path,input,before,after,rust_prefix,rust_direct,char_indices,after/before,rust_direct/rust_prefix,before/rust_prefix,after/rust_direct,after/char_indices")
    for name, methods in rows.items():
        assert len(methods) == 5 and all(len(times) == 20 for times in methods.values())
        times = [statistics.median(methods[m]) for m in ("before","after","rust_prefix","rust_direct","char_indices")]
        b,a,rp,rd,ci=times
        values = times + [a/b, rd/rp, b/rp, a/rd, a/ci]
        print(f"{Path(file).name},{name},"+",".join(f"{v:.6f}" for v in values))
