"""Verify the stored timing and work records. Write per-placement timing summaries."""

import csv
import gzip
import hashlib
import importlib.util
import io
import itertools
import statistics
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("timing", HERE.parents[1] / "verify.py")
timing = importlib.util.module_from_spec(spec)
spec.loader.exec_module(timing)

METHODS = ("normal", "early", "late", "rust_original", "rust_matched", "rust_std")
TIMING = ("normal_first.csv", "variants_first.csv", "sections.txt",
          "normal_first-addresses.txt", "variants_first-addresses.txt")
COUNTS = ("current-counts.csv", "previous-counts.csv", "alternate-rust-counts.csv")
SANITIZERS = ("current-sanitizer.csv", "previous-sanitizer.csv")


def read_archive():
    got = {}
    manifest = csv.DictReader((HERE / "manifest.csv").open())
    for row in manifest:
        study, runner, name = (row[k] for k in ("study", "runner", "data"))
        key = (study, runner, name)
        expected_path = f"raw/{study}-{runner}-{name}.gz"
        if row["archive"] != expected_path or key in got:
            raise ValueError(f"{key}: wrong or duplicated archive")
        data = gzip.decompress((HERE / expected_path).read_bytes())
        if hashlib.sha256(data).hexdigest() != row["sha256"] or len(data) != int(row["uncompressed_bytes"]):
            raise ValueError(f"{key}: SHA-256 or size mismatch")
        got[key] = data
    expected = {("emission", "ubuntu-24.04", "emission-cost.csv")}
    for runner in timing.RUNNERS:
        expected.update(("timing", runner, f) for f in TIMING)
        expected.update(("work", runner, f) for f in (*COUNTS, *SANITIZERS, "compile.csv", "sections.txt"))
    if expected != got.keys():
        raise ValueError("archive does not cover every run")
    return got


def read_counts(data, quick):
    sizes = {0, 1, *timing.SIZES}
    if quick:
        sizes -= {4096, 32768}
    cases = itertools.product(sizes, timing.PATTERNS, (0, 1))
    methods = ("rails", "rust_powersort", "rust_std")
    expected = set(itertools.product(cases, methods))
    result = {}
    for row in csv.DictReader(io.StringIO(data.decode("ascii"))):
        case = (int(row["n"]), row["pattern"], int(row["descending"]))
        key = (case, row["implementation"])
        if key not in expected or key in result or (row["batch"], row["round"]) != ("1", "0"):
            raise ValueError(f"unexpected work sample {key}")
        result[key] = tuple(int(row[c]) for c in timing.COUNTERS)
    if expected != result.keys():
        raise ValueError("incomplete work sample")
    return result


def check_costs(data, keys, expected):
    seen = set()
    for row in csv.DictReader(io.StringIO(data.decode("ascii"))):
        key = tuple(row[k] for k in keys)
        if key in seen or int(row["wall_ns"]) <= 0:
            raise ValueError(f"invalid compilation sample {key}")
        seen.add(key)
    if seen != set(expected):
        raise ValueError("incomplete compilation sample")


def main():
    raw = read_archive()
    csv_out = csv.writer(sys.stdout, lineterminator="\n")
    csv_out.writerow(("runner", "placement", "method", "reference", "within_1.2", "geomean", "worst",
                      "n", "pattern", "descending", "mixed_32768_ascending"))
    for runner in timing.RUNNERS:
        def work(file):
            return raw["work", runner, file]

        counted = [read_counts(work(file), False) for file in COUNTS]
        if counted[0] != counted[1] or counted[0] != counted[2]:
            raise ValueError(f"{runner}: independent implementation counters differ")
        for (case, method), counts in counted[0].items():
            if method == "rails" and counts != counted[0][case, "rust_powersort"]:
                raise ValueError(f"{runner}: Rails/Rust work differs for {case}")
        for file in SANITIZERS:
            read_counts(work(file), True)
        check_costs(work("compile.csv"), ("round", "method"),
                    itertools.product(map(str, range(14)), ("previous", "current")))
        for order in timing.ORDERS:
            data = raw["timing", runner, order + ".csv"]
            times = timing.medians(data, METHODS, order)
            for method in METHODS[:3]:
                for ref in ("normal", "early", *METHODS[3:]):
                    ratios = {c: times[c, method] / times[c, ref] for c in timing.CASES}
                    worst = max(ratios, key=ratios.get)
                    csv_out.writerow((runner, order, method, ref, sum(v <= timing.LIMIT for v in ratios.values()),
                                      timing.rounded(statistics.geometric_mean(ratios.values())),
                                      timing.rounded(ratios[worst]), *worst,
                                      timing.rounded(ratios[32768, "runs", 0])))
    check_costs(raw["emission", "ubuntu-24.04", "emission-cost.csv"], ("fixture", "round", "compiler"),
                itertools.product(("small", "ordering"), map(str, range(24)), ("ordinary", "receiver")))


if __name__ == "__main__":
    main()
