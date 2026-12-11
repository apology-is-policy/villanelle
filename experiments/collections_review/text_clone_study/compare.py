"""Pair the original and revised clone observations, then check linker retention."""
import csv
from collections import defaultdict
from pathlib import Path

HERE = Path(__file__).resolve().parent


def read(name):
    with (HERE / name).open(newline="") as stream:
        return list(csv.DictReader(stream))


def measurements():
    pairs = defaultdict(dict)
    for row in read("timing.csv"):
        key = tuple(row[name] for name in ("linker", "opt", "literals", "length", "case"))
        candidate = row["candidate"]
        assert candidate not in pairs[key], (key, candidate)
        pairs[key][candidate] = row
    assert len(pairs) == 336
    for key, pair in pairs.items():
        before, after = pair["0"], pair["1"]
        assert before["checksum"] == after["checksum"], key
        assert before["iterations"] == after["iterations"] == "16384", key
        for row in (before, after):
            low, middle, high = (float(row[field]) for field in ("second_ns", "median_ns", "tenth_ns"))
            assert 0 < low <= middle <= high, key
        yield key, before["median_ns"], after["median_ns"]


def main():
    grouped = {key: (before, after) for key, before, after in measurements()}
    sizes = read("sizes.csv")
    retention = read("linked.csv")
    for linker in ("gnu", "lld", "apple"):
        print(linker, "1,024 literals of 4,096 bytes at -O2")
        for case in ("literal", "suffix", "prefix", "foreign", "mixed", "returned"):
            before, after = grouped[linker, "2", "1024", "4096", case]
            print(f"  {case:8} {before:>8} -> {after:>8} ns")
        stripped = {
            row["candidate"]: int(row["dead_strip_binary_bytes"])
            for row in sizes
            if (row["linker"], row["opt"], row["literals"], row["length"])
            == (linker, "2", "1024", "4096")
        }
        print(f"  one-literal executable {stripped['0']} -> {stripped['1']} bytes")
        observed = defaultdict(list)
        for row in retention:
            if row["linker"] == linker and row["qualified"] == "1":
                workload = row["opt"], row["literals"], row["length"]
                observed[workload].append((row["keep"], row["extent"]))
        assert observed
        for workload, cells in observed.items():
            assert sorted(cells) == [("0", "0"), ("1", "7")], (linker, workload, cells)
    print(f"{len(grouped)} pairs with equal iteration counts and checksums")


if __name__ == "__main__":
    main()
