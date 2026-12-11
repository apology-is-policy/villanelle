"""Verify the workload schedule and report medians in ns per complete owning sort."""
import argparse
import csv
import hashlib
from collections import Counter, defaultdict
from pathlib import Path
from statistics import median

METHODS = ["ordinary", "local_copy", "split", "rust_adjacent", "rust_std", "ordinary_duplicate"]
SLOTS = [0, 1, 5, 2, 4, 3]
CASES = [(4096, "random", 1), (4096, "random", 0), (31, "reverse", 0)]


def read_layout(directory, label):
    path = directory / f"{label}.csv"
    hashes = dict(line.split(None, 1)[::-1] for line in (directory / "timing.sha256").read_text().splitlines())
    assert hashlib.sha256(path.read_bytes()).hexdigest() == hashes[path.name]
    samples = list(csv.DictReader(path.open()))
    assert len(samples) == len(CASES) * 37 * len(METHODS)
    values = defaultdict(list)
    for (n, pattern, down) in CASES:
        by_slot = Counter()
        by_pair = Counter()
        for round_number in range(37):
            previous = None
            for slot, step in enumerate(SLOTS):
                r = samples.pop(0)
                method = METHODS[(round_number + step) % len(METHODS)]
                assert (int(r["n"]), r["pattern"], int(r["descending"])) == (n, pattern, down)
                assert int(r["round"]) == round_number and r["implementation"] == method
                batch = int(r["batch"])
                assert batch == (4 if n == 4096 else 256)
                if round_number:
                    by_slot[method, slot] += 1
                    if previous is not None:
                        by_pair[previous, method] += 1
                    values[n, down, method].append(int(r["ns"]) / batch)
                previous = method
        assert len(by_slot) == 36 and set(by_slot.values()) == {6}
        assert len(by_pair) == 30 and set(by_pair.values()) == {6}
    return values


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directories", type=Path, nargs="+")
    args = parser.parse_args()
    output = csv.writer(__import__("sys").stdout)
    output.writerow(["runner", "layout", "n", "descending", "implementation", "median_ns", "versus_ordinary", "versus_rust_adjacent", "versus_rust_std"])
    for directory in args.directories:
        addresses = []
        for label in ["a", "b"]:
            symbols = {parts[-1]: int(parts[0], 16) for line in (directory / f"{label}.addresses").read_text().splitlines() if (parts := line.split()) and len(parts) == 4}
            addresses.append(symbols["vn2_call_arrange"] < symbols["split_vn2_call_arrange"])
            values = read_layout(directory, label)
            for n, _, down in CASES:
                medians = {m: median(values[n, down, m]) for m in METHODS}
                for method, result in medians.items():
                    output.writerow([directory.name, label, n, down, method, f"{result:.3f}", *[f"{result/medians[m]:.6f}" for m in ["ordinary", "rust_adjacent", "rust_std"]]])
        assert addresses == [True, False]


if __name__ == "__main__":
    main()
