"""Recompute the whole-sort timing comparisons from the archived CSV bytes."""
import argparse
import csv
import gzip
import hashlib
import io
import itertools
import statistics
import sys
from fractions import Fraction
from pathlib import Path

HERE = Path(__file__).resolve().parent
SIZES = (31, 32, 33, 63, 64, 65, 257, 4096, 32768)
PATTERNS = ("sorted", "reverse", "equal", "duplicates", "random", "runs")
CASES = tuple(itertools.product(SIZES, PATTERNS, (0, 1)))
METHODS = {
    "direction": ("normal", "prepare", "merge", "both"),
    "guard": ("normal", "pure_copy", "guard_attribute", "guard_copy"),
    "needed": ("normal", "guard_copy", "needed_copy"),
    "first-read": ("normal", "lazy", "captured", "split"),
}
RUNNERS = ("ubuntu-22.04", "ubuntu-24.04", "ubuntu-24.04-arm")
ORDERS = ("normal_first", "variants_first")
REFERENCES = ("rust_powersort", "rust_std")
COUNTERS = ("comparisons", "rows_written", "scratch_rows", "stack_peak", "pushes",
            "pops", "allocations", "requested_bytes", "peak_live_bytes", "frees")
COLUMNS = ("n", "pattern", "descending", "round", "implementation", "batch", "ns", *COUNTERS)
LIMIT = Fraction(6, 5)


def medians(data, methods, name):
    """Check all round, case and method cells, then reduce retained ns per sort."""
    rows = csv.DictReader(io.StringIO(data.decode("ascii")))
    if tuple(rows.fieldnames or ()) != COLUMNS:
        raise ValueError(f"{name}: unexpected timing columns")
    timings = {(case, method): {} for case in CASES for method in methods}
    for line, row in enumerate(rows, 2):
        case = (int(row["n"]), row["pattern"], int(row["descending"]))
        n = case[0]
        cell = (case, row["implementation"])
        trial, batch, ns = (int(row[key]) for key in ("round", "batch", "ns"))
        if cell not in timings or trial not in range(12) or trial in timings[cell]:
            raise ValueError(f"{name}:{line}: unexpected or repeated sample {cell}, round {trial}")
        if batch != max(1, min(256, 16384 // n)) or ns <= 0:
            raise ValueError(f"{name}:{line}: unexpected batch or time")
        if None in row or any(row[field] != "0" for field in COUNTERS):
            raise ValueError(f"{name}:{line}: expected uninstrumented timing record")
        timings[cell][trial] = Fraction(ns, batch)
    result = {}
    for cell, samples in timings.items():
        if samples.keys() != set(range(12)):
            raise ValueError(f"{name}: incomplete samples for {cell}")
        result[cell] = statistics.median(samples[trial] for trial in range(1, 12))
    return result


def read_series():
    with (HERE / "series.csv").open(newline="") as src:
        series = list(csv.DictReader(src))
    expected = set(itertools.product(METHODS, RUNNERS, ORDERS))
    for entry in series:
        study, runner, order = (entry[key] for key in ("study", "runner", "link_order"))
        key = (study, runner, order)
        if key not in expected:
            raise ValueError(f"Unexpected or duplicated series: {key}")
        expected.remove(key)
        name = f"raw/{study}-{runner}-{order}.csv.gz"
        if entry["archive"] != name:
            raise ValueError(f"{key}: file name disagrees with series")
        data = gzip.decompress((HERE / name).read_bytes())
        if len(data) != int(entry["csv_bytes"]) or hashlib.sha256(data).hexdigest() != entry["csv_sha256"]:
            raise ValueError(f"{name}: uncompressed size or SHA-256 disagrees with manifest")
        yield key, medians(data, METHODS[study] + REFERENCES, name)
    if expected:
        raise ValueError(f"Missing series: {sorted(expected)}")


def rounded(value):
    return f"{float(value):.4f}"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cases", action="store_true", help="emit every workload and median in ns per sort")
    cases = parser.parse_args().cases
    writer = csv.writer(sys.stdout, lineterminator="\n")
    header = ["study", "runner", "link_order", "implementation"]
    if cases:
        header.extend(("n", "pattern", "descending", "ns_per_sort", "normal_ns_per_sort",
                       "rust_powersort_ns_per_sort", "rust_std_ns_per_sort", "vs_powersort", "vs_std"))
    else:
        header.extend(("vs_normal_geomean", "reference", "within_1.2", "cases", "geomean", "worst",
                       "worst_n", "worst_pattern", "worst_descending"))
    writer.writerow(header)
    for (study, runner, order), times in read_series():
        for method in METHODS[study]:
            prefix = [study, runner, order, method]
            if cases:
                for case in CASES:
                    value = times[case, method]
                    ps, std = (times[case, ref] for ref in REFERENCES)
                    results = (value, times[case, "normal"], ps, std, value / ps, value / std)
                    writer.writerow([*prefix, *case, *(rounded(x) for x in results)])
                continue
            vs_normal = statistics.geometric_mean(times[c, method] / times[c, "normal"] for c in CASES)
            for ref in REFERENCES:
                ratios = {c: times[c, method] / times[c, ref] for c in CASES}
                worst = max(ratios, key=ratios.get)
                writer.writerow([*prefix, rounded(vs_normal), ref,
                                 sum(x <= LIMIT for x in ratios.values()), len(ratios),
                                 rounded(statistics.geometric_mean(ratios.values())),
                                 rounded(ratios[worst]), *worst])


if __name__ == "__main__":
    main()
