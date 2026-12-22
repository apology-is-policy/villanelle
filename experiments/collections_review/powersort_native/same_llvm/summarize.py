"""The times of the study by variant and place, against Rust.

usage: summarize.py PATH...
A PATH is the output directory of hosted.sh, or a file of raw/ (what `--pack`
made of such a directory). `summarize.py --pack DIRECTORY FILE.csv.gz` packs one.
"""
import csv, gzip, math, statistics as st, sys
from collections import defaultdict
from pathlib import Path

PLACES = (0, 16, 32, 48)
FIELDS = ["place", "n", "pattern", "descending", "round", "implementation", "batch", "ns"]
# The names under which driver.c times the four.
VARIANTS = {"current": "clang", "block_move": "one LLVM", "published": "one LLVM, no wish",
            "rust_matched": "rust"}


def rows(path):
    if path.is_file():
        with gzip.open(path, "rt", newline="") as file:
            yield from csv.DictReader(file)
        return
    for place in PLACES:
        with open(path / f"{place}.csv", newline="") as file:
            for row in csv.DictReader(file):
                if row["implementation"] in VARIANTS:
                    yield {"place": place} | {name: row[name] for name in FIELDS[1:]}


def mean(values):
    return math.exp(sum(map(math.log, values)) / len(values))


def cell(ratios):
    return f"{mean(ratios):.3f}, {sum(ratio > 1.2 for ratio in ratios)}, {max(ratios):.3f}"


def medians(path):
    times = defaultdict(list)
    for row in rows(path):
        if int(row["round"]):  # the first round is dropped
            case = int(row["n"]), row["pattern"], row["descending"]
            key = case, VARIANTS[row["implementation"]], int(row["place"])
            times[key].append(int(row["ns"]) / int(row["batch"]))
    assert len(times) == 108 * 4 * 4 and all(len(v) == 11 for v in times.values()), path
    return {key: st.median(v) for key, v in times.items()}


def main(paths):
    print("Each cell: the geometric mean of the 108 ratios to Rust's mean over its four places,")
    print("how many are over 1.2, and the worst.\n")
    print("| Machine | Variant | " + " | ".join(f"place {p}" for p in PLACES) + " | slowest place |")
    print("| --- | --- |" + " --- |" * 5)
    for path in paths:
        time = medians(path)
        cases = sorted({case for case, _, _ in time})
        base = {case: mean([time[case, "rust", p] for p in PLACES]) for case in cases}
        for variant in VARIANTS.values():
            each = [cell([time[c, variant, p] / base[c] for c in cases]) for p in PLACES]
            slowest = cell([max(time[c, variant, p] for p in PLACES) / base[c] for c in cases])
            name = path.name.removesuffix(".csv.gz")
            print(f"| {name} | {variant} | " + " | ".join(each) + f" | {slowest} |")


if sys.argv[1] == "--pack":
    with open(sys.argv[3], "wb") as raw, gzip.GzipFile("", "wb", 9, raw, 0) as packed:
        import io
        text = io.TextIOWrapper(packed, newline="")
        writer = csv.DictWriter(text, FIELDS, lineterminator="\n")
        writer.writeheader()
        writer.writerows(rows(Path(sys.argv[2])))
        text.flush()
else:
    main([Path(name) for name in sys.argv[1:]])
