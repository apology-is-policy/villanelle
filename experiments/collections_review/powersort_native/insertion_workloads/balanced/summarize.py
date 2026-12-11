"""Validate method order and print per-input medians against matched Rust."""
from collections import Counter, defaultdict
from pathlib import Path
import csv
import gzip
import statistics
import sys

writer = csv.writer(sys.stdout, lineterminator="\n")
writer.writerow(["sample", "n", "pattern", "descending", "source_over_original_rust",
                 "directed_over_block_rust"])
files = sorted(Path(__file__).resolve().parent.glob("*.csv.gz"))
assert len(files) == 6
for path in files:
    rounds = defaultdict(lambda: defaultdict(list))
    with gzip.open(path, "rt") as source:
        for row in csv.DictReader(source):
            key = int(row["n"]), row["pattern"], int(row["descending"])
            rounds[key][int(row["round"])].append(row)
    assert len(rounds) == 7
    for case, observations in sorted(rounds.items()):
        assert sorted(observations) == list(range(37))
        slots, preceding = Counter(), Counter()
        ns = defaultdict(list)
        for i in range(1, 37):
            rows = observations[i]
            methods = [row["implementation"] for row in rows]
            assert len(methods) == len(set(methods)) == 6
            slots.update(enumerate(methods))
            preceding.update(zip(methods, methods[1:]))
            for row in rows:
                ns[row["implementation"]].append(int(row["ns"]) / int(row["batch"]))
        assert len(slots) == 36 and set(slots.values()) == {6}
        assert len(preceding) == 30 and set(preceding.values()) == {6}
        medians = {method: statistics.median(values) for method, values in ns.items()}
        writer.writerow([path.name.removesuffix(".csv.gz"), *case,
                         f"{medians['normal'] / medians['rust_original']:.6f}",
                         f"{medians['directed_block'] / medians['rust_matched']:.6f}"])
