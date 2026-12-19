"""Report retained-header timings after checking the fields in each summary."""
import csv
from pathlib import Path
import sys

from measure import CASES, MODES


def read(path):
    with path.open(newline="") as src:
        rows = list(csv.DictReader(src))
    medians = {}
    for row in rows:
        kind, writer, encoder = (row[k] for k in ("record", "writer", "encoder"))
        size, count = int(row["payload"]), int(row["count"])
        key = (kind, size, count, writer, encoder)
        assert key not in medians, key
        case = (kind, size, count)
        assert case in CASES and (writer, encoder) in MODES, key
        cold = int(encoder != "rust")
        batch = count if encoder == "villanelle" else cold
        guard = int(writer == "guarded")
        body = 0 if kind == "short" else size
        length = 84 if kind == "short" else 93 + body
        for prefix, headers in (("", cold), ("batch_", batch)):
            fields = ("calls", "peak", "requested", "vn_copy", "vn_move")
            measured = [int(row[prefix + f]) for f in fields]
            assert measured == [6 * headers, 128 * cold, 252 * headers, 0, 0], key
        io = [int(row[f]) for f in ("writev", "pwrite", "transferred", "borrowed")]
        assert io == [1, guard, length + guard, body], key
        lo, median, hi = (float(row[f + "_ns"]) for f in ("min", "median", "max"))
        assert 0 < lo <= median <= hi < float("inf"), key
        medians[key] = median
    assert len(medians) == len(CASES) * len(MODES), path
    return medians


def compare(path):
    medians = read(path)
    print(path.name)
    print("record payload writer fresh_ns reuse_ns rust_ns saved_pct over_rust_pct")
    for case in CASES:
        for writer in ("direct", "guarded"):
            fresh, reuse, rust = (medians[(*case, writer, name)]
                                  for name in ("villanelle", "reuse", "rust"))
            saved = 100 * (1 - reuse / fresh)
            over = 100 * (reuse / rust - 1)
            print(*case[:2], writer, fresh, reuse, rust, f"{saved:.1f}", f"{over:.1f}")


if __name__ == "__main__":
    if len(sys.argv) < 2:
        sys.exit("usage: compare.py SUMMARY.csv ...")
    for arg in sys.argv[1:]:
        compare(Path(arg))
