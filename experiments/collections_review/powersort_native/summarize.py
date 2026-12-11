"""Verify matching work and report median nanoseconds for each complete public sort."""
import csv
import statistics
import sys
from collections import defaultdict
from pathlib import Path


def rows(path):
    with open(path) as source:
        return list(csv.DictReader(source))


def key(row):
    return int(row["n"]), row["pattern"], int(row["descending"])


def timings(path):
    trials = defaultdict(lambda: defaultdict(list))
    for row in rows(path):
        if int(row["round"]) != 0:
            ns_per_call = int(row["ns"]) / int(row["batch"])
            trials[key(row)][row["implementation"]].append(ns_per_call)
    assert len(trials) == 9 * 6 * 2
    return trials


def check_counts():
    groups = defaultdict(dict)
    for row in rows("counts.csv"):
        groups[key(row)][row["implementation"]] = row
    assert len(groups) == 11 * 6 * 2
    matched = (
        "comparisons", "rows_written", "scratch_rows", "stack_peak", "pushes",
        "pops", "allocations", "requested_bytes", "peak_live_bytes", "frees",
    )
    columns = ("n", "pattern", "descending", "implementation", *matched)
    with Path("metrics.csv").open("w") as output:
        writer = csv.DictWriter(output, columns, extrasaction="ignore", lineterminator="\n")
        writer.writeheader()
        for case, group in groups.items():
            rails, rust = group["rails"], group["rust_powersort"]
            for field in matched:
                assert rails[field] == rust[field], (case, field, rails[field], rust[field])
            expected_scratch = int(rails["n"]) // 2 if int(rails["pushes"]) else 0
            assert int(rails["scratch_rows"]) == expected_scratch, case
            for name, row in group.items():
                if name == "rust_std":
                    for field in ("rows_written", "scratch_rows", "stack_peak", "pushes", "pops"):
                        row[field] = "NA"
                writer.writerow(row)


def write_medians(source, output, names, baseline):
    with open(output, "w") as file:
        writer = csv.writer(file, lineterminator="\n")
        if baseline:
            cols = ("rails_ns", "powersort_ns", "std_ns", "rails_to_powersort", "rails_to_std")
        else:
            cols = names
        writer.writerow(("n", "pattern", "descending", *cols))
        for case, methods in timings(source).items():
            assert set(methods) == set(names)
            assert all(len(trials) == 11 for trials in methods.values())
            values = [statistics.median(methods[n]) for n in names]
            if baseline:
                rails, matched, standard = values
                values.extend((rails / matched, rails / standard))
            writer.writerow((*case, *values))


if __name__ == "__main__":
    if len(sys.argv) == 1:
        check_counts()
        write_medians("time.csv", "medians.csv", ["rails", "rust_powersort", "rust_std"], True)
    else:
        source, output, *names = sys.argv[1:]
        write_medians(source, output, names, False)
