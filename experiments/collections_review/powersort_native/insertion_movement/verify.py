"""Reconcile logical writes, allocator counters, operand traces and per-sort medians."""
import csv
from hashlib import sha256
from pathlib import Path
import sys

def load(mode):
    rows = (Path(mode) / "counts.csv").read_text().splitlines()
    result = {}
    for row in csv.DictReader(rows):
        if row["implementation"] in {"rails", "rust_powersort"}:
            key = row["n"], row["pattern"], row["descending"], row["implementation"]
            assert key not in result
            result[key] = row
    assert len(result) == 264
    return result

old, new = load("original"), load("candidate")
fields = tuple(c for c in next(iter(old.values())) if c not in {"implementation", "ns", "rows_written"})
assert old.keys() == new.keys()
for key in old:
    a, b = old[key], new[key]
    assert all(a[c] == b[c] for c in fields), (key, a, b)
    assert int(b["rows_written"]) <= int(a["rows_written"]), key
    if sys.argv[1:] in (["direction"], ["single"]):
        assert b["rows_written"] == a["rows_written"], key
    other = new[(*key[:3], "rust_powersort")]
    assert other["rows_written"] == b["rows_written"], key
for pattern, down in (("duplicates", "0"), ("random", "1")):
    for method in ("rails", "rust_powersort"):
        name = f"trace-{method}-{pattern}-{down}.bin"
        before = (Path("original") / name).read_bytes()
        after = (Path("candidate") / name).read_bytes()
        row = new["4096", pattern, down, method]
        assert len(before) == 16 * int(row["comparisons"]) and before == after
        print(pattern, down, method, "comparisons", row["comparisons"], "ordered-pairs-sha256",
              sha256(after).hexdigest(), "writes", old["4096", pattern, down, method]["rows_written"],
              "->", row["rows_written"], "allocations", row["allocations"], "bytes", row["requested_bytes"])
with Path("summary.csv").open() as source:
    r = csv.reader(source)
    next(r)
    groups = {}
    for layout,mode,pattern,down,scheme,method,ns,_ in r:
        if scheme == "2":
            groups.setdefault((layout,mode,pattern,down),{})[method] = float(ns)
    assert len(groups) == 12
    writer = csv.writer(sys.stdout)
    writer.writerow(["layout","storage","pattern","down","ordinary_ns","candidate_ns","early_ns","rust_ns","rust_block_ns","std_ns","candidate/ordinary","candidate/rust_block","candidate/rust","candidate/std"])
    for key, times in sorted(groups.items()):
        by_probe = {
            "movement": ("ordinary", "block", "early_copy"),
            "direction": ("block", "directed", "ordinary_source"),
            "single": ("directed", "single", "ordinary_source"),
        }
        names = by_probe[sys.argv[1]] + ("rust_original", "rust_block", "rust_std")
        writer.writerow([*key, *(times[n] for n in names), *(f'{times[names[1]]/times[n]:.5f}' for n in (names[0],"rust_block","rust_original","rust_std"))])
