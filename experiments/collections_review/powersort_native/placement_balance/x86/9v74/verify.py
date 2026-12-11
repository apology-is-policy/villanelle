"""Validate the exact-host subset, address crossover, corpus, timings, and denominators."""
import csv
import gzip
from pathlib import Path
import statistics
import sys
import collections

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parents[1]))
sys.dont_write_bytecode = True
from verify_archive import verify


def main():
    hosts = list(csv.DictReader((HERE / "hosts.tsv").open(), delimiter="\t"))
    assert [r["replica"] for r in hosts] == list("1234")
    selected = {f"placement-9v74-{r['replica']}" for r in hosts if r["matched"] == "true"}
    assert selected == {"placement-9v74-1"}
    assert all((r["model"] == "AMD EPYC 9V74 80-Core Processor" and r["clang"] == "15.0.7") == (r["matched"] == "true") for r in hosts)
    assert verify(HERE, selected, "timings-x86") == 36
    groups = collections.defaultdict(lambda: collections.defaultdict(list))
    for variant in "ab":
        archive = HERE / f"raw/placement-9v74-1-measure-{variant}.csv.gz"
        with gzip.open(archive, "rt") as source:
            for row in csv.DictReader(source):
                if row["schedule"] == "2":
                    case = (variant, row["mode"], row["n"], row["pattern"], row["descending"])
                    groups[case][row["method"]].append(int(row["ns"]) / int(row["batch"]))
    out = csv.writer(sys.stdout, lineterminator="\n")
    refs = ("ordinary", "rust_original", "rust_split", "rust_std")
    out.writerow(("layout","mode","n","pattern","descending","early_ns_per_sort",*refs))
    for group, samples in sorted(groups.items()):
        early = statistics.median(samples["early"])
        out.writerow((*group,early,*(f"{early/statistics.median(samples[ref]):.6f}" for ref in refs)))


if __name__ == "__main__":
    main()
