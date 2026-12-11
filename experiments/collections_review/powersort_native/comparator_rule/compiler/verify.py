"""Recompute the original-scan Rust and standard stable-sort comparisons."""
import csv
import gzip
import hashlib
import importlib.util
import statistics
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("timing", HERE.parent / "verify.py")
timing = importlib.util.module_from_spec(spec)
spec.loader.exec_module(timing)
METHODS = ("current", "previous", "rust_original", "rust_matched", "rust_std")


def main():
    writer = csv.writer(sys.stdout, lineterminator="\n")
    writer.writerow(("runner", "placement", "method", "reference", "within_1.2", "geomean", "worst", "size", "pattern", "descending"))
    files = set()
    for row in csv.DictReader((HERE / "manifest.csv").open()):
        runner, data = row["runner"], row["data"]
        key = (runner, data)
        if key in files:
            raise ValueError(f"duplicate archive entry {key}")
        files.add(key)
        raw = gzip.decompress((HERE / row["archive"]).read_bytes())
        if len(raw) != int(row["uncompressed_bytes"]) or hashlib.sha256(raw).hexdigest() != row["sha256"]:
            raise ValueError(f"{key}: size or SHA-256 disagrees with manifest")
        if data == "sections.txt":
            continue
        times = timing.medians(raw, METHODS, data)
        for method in ("current", "previous"):
            for ref in ("previous", "rust_original", "rust_matched", "rust_std"):
                ratios = {c: times[c, method] / times[c, ref] for c in timing.CASES}
                worst = max(ratios, key=ratios.get)
                writer.writerow((runner, data.removesuffix(".csv"), method, ref, sum(v <= timing.LIMIT for v in ratios.values()), timing.rounded(statistics.geometric_mean(ratios.values())), timing.rounded(ratios[worst]), *worst))
    expected = {(r, f) for r in timing.RUNNERS for f in ("current_first.csv", "previous_first.csv", "sections.txt")}
    if files != expected:
        raise ValueError("archive does not contain two placements and object sections for every runner")


if __name__ == "__main__":
    main()
