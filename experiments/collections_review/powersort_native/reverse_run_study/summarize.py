"""Write public-call and stage medians from the archived individual timings."""
import csv
import gzip
from collections import defaultdict
from pathlib import Path
from statistics import median
import sys

folder = Path(__file__).resolve().parent
writer = csv.writer(sys.stdout, lineterminator="\n")
writer.writerow(("study", "job", "layout", "n", "pattern", "descending", "implementation",
                 "batch", "trials", "ns_per_call", "over_rust_original", "over_rust_matched"))
for data in sorted((folder / "raw").glob("*.csv.gz")):
    groups = defaultdict(list)
    batches = defaultdict(set)
    rounds = defaultdict(set)
    with gzip.open(data, "rt") as source:
        for record in csv.DictReader(source):
            key = tuple(record[field] for field in ("job", "layout", "n", "pattern", "descending", "implementation"))
            draw = int(record["round"])
            if draw == 0:
                continue
            assert draw not in rounds[key] and int(record["batch"]) > 0
            rounds[key].add(draw)
            batches[key].add(int(record["batch"]))
            groups[key].append(int(record["ns"]) / int(record["batch"]))
    for key, times in groups.items():
        assert rounds[key] == set(range(1, 37)) and len(batches[key]) == 1
        ns = median(times)
        original = median(groups[(*key[:-1], "rust_original")])
        matched = median(groups[(*key[:-1], "rust_matched")])
        writer.writerow((data.name.split(".")[0], *key, next(iter(batches[key])),
                         len(times), f"{ns:.6f}", f"{ns/original:.6f}", f"{ns/matched:.6f}"))
