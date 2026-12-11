"""Validate the crossed executable addresses, treatment balance, and ring ownership."""
import collections
import csv
import hashlib
import itertools
from pathlib import Path
import statistics
import sys

NAMES = ("ordinary", "early", "late", "rust_original", "rust_split", "rust_std")
CASE_SET = {(pat, down) for pat, down in (("runs", "0"), ("runs", "1"), ("random", "0"), ("sorted", "0"))}


def addresses(a, b):
    def load(file):
        # Internal helper #6 is local in each of the three renamed objects.
        all_symbols = {}
        for line in Path(file).read_text().splitlines():
            fields = line.split()
            if len(fields) == 4:
                all_symbols.setdefault(fields[3], []).append(int(fields[0], 16))
        return all_symbols

    left, right = load(a), load(b)
    for symbol in ("main", "late_vn2_call_arrange", "rust_powersort", "scan_powersort", "rust_standard"):
        assert left[symbol] == right[symbol], symbol
    for ordinary, early in (("vn2_call_arrange", "early_vn2_call_arrange"),
                            ("vn2_call_ordering__prepare_run_27e8_direction_27e9_", "early_vn2_call_ordering__prepare_run_27e8_direction_27e9_")):
        print(ordinary, left[ordinary], right[ordinary], early, left[early], right[early])
        # Later public wrapper offsets within each object can differ after the changed function.
        if ordinary == "vn2_call_arrange":
            assert left[ordinary] == right[early] and right[ordinary] == left[early]
    assert len(left["vn2_ctrl_6"]) == len(right["vn2_ctrl_6"]) == 3
    assert left["vn2_ctrl_6"] == right["vn2_ctrl_6"], "prepare function entries did not exchange positions"
    print("hot prepare addresses", left["vn2_ctrl_6"])


def timings(files, x86=False):
    sizes = {("duplicates", "0"):4096, ("random", "1"):4096, ("runs", "0"):32768} if x86 else {k:32768 for k in CASE_SET}
    schedules = []
    summary = csv.writer(sys.stdout, lineterminator="\n")
    summary.writerow(["layout", "mode", "pattern", "descending", "schedule", "method", "median_ns", "ratio_to_ordinary"])
    for file in files:
        order = hashlib.sha256()
        samples = collections.defaultdict(list)
        counts = collections.Counter()
        rings = collections.defaultdict(set)
        for row in csv.DictReader(Path(file).open()):
            mode, pat, down = (row[k] for k in ("mode", "pattern", "descending"))
            case = mode, pat, down
            scheme, repeat, phase, slot = (int(row[k]) for k in ("schedule", "repeat", "phase", "slot"))
            pred, method = row["predecessor"], row["method"]
            ns = int(row["ns"])
            assert ns > 0 and int(row["n"]) == sizes[pat, down]
            batch = int(row.get("batch", 1))
            assert batch == (4 if sizes[pat, down] == 4096 else 1)
            for field in ("vector_address", "first_owner_address"):
                ptrs = row[field].split("|")
                assert len(ptrs) == len(set(ptrs)) == batch and all(int(v,16) for v in ptrs)
            assert mode in ("fresh", "pooled") and pred in NAMES and method in NAMES
            pool = slot % 6
            if mode == "pooled":
                rings[pat, down, pool].add((row["vector_address"], row["first_owner_address"]))
            order.update(repr((case, scheme, repeat, phase, slot, pred, method)).encode())
            samples[case, scheme, method].append(ns / batch)
            if scheme == 2:
                counts[case, repeat, pool, pred, method] += 1
        cases = {(mode, pat, down) for mode in ("fresh", "pooled") for pat, down in sizes}
        expected = set(itertools.product(cases, range(3), range(6), NAMES, NAMES))
        assert set(counts) == expected and set(counts.values()) == {1}, "unbalanced pairs"
        assert len(rings) == len(sizes) * 6 and all(len(ptrs) == 1 for ptrs in rings.values())
        for (pat, down), n in sizes.items():
            for side in range(2):
                pointers = {p for i in range(6) for p in next(iter(rings[pat, down, i]))[side].split("|")}
                assert len(pointers) == 6 * (4 if n == 4096 else 1)
        schedules.append(order.hexdigest())
        for case in sorted(cases):
            for scheme in range(3):
                methods = tuple(m for m in NAMES if scheme != 0 or m != "late")
                for m in methods:
                    values = samples[case, scheme, m]
                    assert len(values) == (15, 18, 108)[scheme]
                    ns = statistics.median(values)
                    base = statistics.median(samples[case, scheme, "ordinary"])
                    summary.writerow([Path(file).stem, *case, scheme, m, ns, f"{ns/base:.5f}"])
    assert len(set(schedules)) == 1, "layouts did not replay the same schedule"


if __name__ == "__main__":
    if sys.argv[1] == "addresses":
        addresses(*sys.argv[2:])
    else:
        timings(sys.argv[2:], sys.argv[1] == "timings-x86")
